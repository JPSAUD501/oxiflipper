// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_infrared::Raw;
use oxiflipper_kit::{Ban, Band, By, Frequency, Lasts, Part, Radio, Refusal, Region, Sent};
use oxiflipper_ports::codes::{Key, Name as PresetName, Step};
use oxiflipper_ports::{self as ports, Limits};
use oxiflipper_sandbox::Drivers;
use oxiflipper_signal::{Level, Pulse};

use crate::{
    AppAir,
    parts::Trouble,
    state::{Answer, Cut, Ears, Name, OnLight, OnRadio, Order, Out, Use},
};

/// The shortest pulse of an app, in microseconds. Neither the radio nor the light makes much of a shorter one, and one of
/// no length at all would never be over.
const SHORTEST: u32 = 10;
/// How long a silence is at least, in microseconds. A shorter one is a pause inside of every signal.
const LEAST_SILENCE: u32 = 100;
/// What the radio gives at most, in dBm (datasheet of the CC1101).
const MOST_POWER: u8 = 12;

const _: () = assert!(Raw::MOST == Sent::LONGEST_PULSES, "light and radio share the room for a signal");
const _: () = assert!(ports::Region::BANDS == Region::BANDS);

/// What does the app's work. All that it began is over when this is dropped.
pub struct Hand<'h, 'a>(pub(crate) &'h AppAir<'a>);

impl Drivers for Hand<'_, '_> {
    async fn air(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let Self(air) = self;
        if !matches!(ask, OnAir::SendRaw { .. } | OnAir::SendPulses { .. }) {
            air.forget_pieces();
        }
        match ask {
            OnAir::SendInfrared { message, lasts } => air.shine(OnLight::Message(message), lasts).await?,
            OnAir::SendRaw { carrier, lengths, lasts, goes_on } => {
                // One of no length joins the two around it, so it stays.
                let lengths = lengths.values().map(|length| if length == 0 { 0 } else { length.max(SHORTEST) });
                if let Some(count) = air.gather(Part::Infrared, lengths, goes_on).await? {
                    air.shine(OnLight::Lengths(carrier, count), lasts).await?;
                }
            }
            OnAir::MakeInfrared { carrier, lasts } => air.shine(OnLight::Made(carrier), lasts).await?,
            OnAir::ListenInfrared => air.listen(Ears::Light).await?,
            OnAir::ListenInfraredRaw { silence } => {
                air.listen(Ears::RawLight { silence: silence.max(LEAST_SILENCE) }).await?;
            }
            OnAir::SendCode { code, on, lasts } => air.transmit(OnRadio::Code(code, on), lasts).await?,
            OnAir::SendPulses { pulses, on, lasts, goes_on } => {
                let pulses = pulses.values().map(|pulse| packed(stretched(pulse)));
                if let Some(count) = air.gather(Part::SubGhz, pulses, goes_on).await? {
                    air.transmit(OnRadio::Pulses(count, on), lasts).await?;
                }
            }
            OnAir::SendPacket { bytes: given, on, lasts } => {
                let mut bytes = [0; Sent::LONGEST_PACKET];
                let count = given.len();
                bytes.get_mut(..count).filter(|_| count > 0).ok_or(Refusal::NotPossible)?.copy_from_slice(given);
                air.transmit(OnRadio::Packet { bytes, count, on }, lasts).await?;
            }
            OnAir::MakeRadio { on, lasts } => air.transmit(OnRadio::Made(on), lasts).await?,
            OnAir::SendFile { file, radio, lasts } => air.press(file, Key::Ok, Step::By(1), radio, lasts).await?,
            OnAir::PressFile { file, key, step, radio, lasts } => air.press(file, key, step, radio, lasts).await?,
            OnAir::Buttons { file } => {
                air.is_free(Part::SubGhz)?;
                if let Answer::Buttons(buttons) = air.ask(Order::Buttons(name(file)?)).await? {
                    to.put(buttons);
                }
            }
            OnAir::Listen { on } => air.listen(Ears::Codes(on)).await?,
            OnAir::ListenRaw { on, silence } => {
                air.listen(Ears::Raw { on, silence: silence.max(LEAST_SILENCE) }).await?;
            }
            OnAir::ListenForPackets { on } => air.listen(Ears::Packets(on)).await?,
            OnAir::Strength { on } => {
                air.is_free(Part::SubGhz)?;
                if let Answer::Strength(strength) = air.ask(Order::Strength(on)).await? {
                    to.put(strength);
                }
            }
            OnAir::MaySend { frequency } => to.put(air.may_send(frequency)?),
            OnAir::Region => to.put(air.rules.region().map(region)),
            OnAir::Frequency { at } => to.put(air.frequency(at).await),
            OnAir::Preset { at } => air.put_preset(at, to).await,
            OnAir::Has(radio) => to.put(air.has(radio).await?),
            // The timer that hears and makes the pulses has no way to a second pin.
            OnAir::Mirror(Some(_)) => return Err(Refusal::NotPossible),
            OnAir::Mirror(None) => {}
        }
        Ok(())
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.0.with(|state| state.keep(part));
        Ok(())
    }

    async fn stop(&mut self, part: Part) {
        let Self(air) = self;
        air.with(|state| state.stop(part));
        air.runner.wake();
        // It is off by the time that the app goes on.
        air.wait(&air.hand, |state| state.sending.as_ref().is_none_or(|out| out.part != part).then_some(())).await;
    }
}

impl Drop for Hand<'_, '_> {
    fn drop(&mut self) {
        self.0.with(|state| {
            (state.order, state.answer, state.is_asked) = (None, None, false);
            [Part::Infrared, Part::SubGhz].into_iter().for_each(|part| state.stop(part));
        });
        self.0.runner.wake();
    }
}

impl AppAir<'_> {
    /// Whether the app does nothing that is in the way of a question about this part. What it listens to there is not.
    fn is_free(&self, part: Part) -> Result<(), Refusal> {
        self.with(|state| match (state.other(part), &state.sending) {
            (Some(other), _) => Err(Refusal::InUse(By::App(other))),
            (None, Some(_)) => Err(Refusal::InUse(By::App(part))),
            (None, None) => Ok(()),
        })
    }

    /// Asks the one with the hardware, and waits for its answer.
    async fn ask(&self, order: Order) -> Result<Answer, Refusal> {
        self.with(|state| (state.order, state.answer, state.is_asked) = (Some(order), None, true));
        self.runner.wake();
        self.wait(&self.hand, |state| state.answer.take().inspect(|_| state.is_asked = false)).await
    }

    /// Ends what the app sends with this part, to send something else.
    async fn make_way(&self, part: Part) -> Result<(), Refusal> {
        self.with(|state| {
            if let Some(other) = state.other(part) {
                return Err(Refusal::InUse(By::App(other)));
            }
            if let Some(out) = &mut state.sending {
                out.cut.get_or_insert(Cut::App);
            }
            Ok(())
        })?;
        self.runner.wake();
        self.wait(&self.hand, |state| state.sending.is_none().then_some(())).await;
        // The person may have gone back since the key.
        self.with(|state| if state.is_over { Err(Refusal::NotAllowed(Ban::Key)) } else { Ok(()) })
    }

    async fn send(&self, part: Part, order: Order) -> Result<(), Refusal> {
        self.make_way(part).await?;
        self.with(|state| state.sending = Some(Out { part, cut: None }));
        self.ask(order).await.map(drop)
    }

    async fn shine(&self, what: OnLight, lasts: Lasts) -> Result<(), Refusal> {
        self.send(Part::Infrared, Order::Light(what, lasts)).await
    }

    async fn transmit(&self, what: OnRadio, lasts: Lasts) -> Result<(), Refusal> {
        self.send(Part::SubGhz, Order::Radio(what, lasts)).await
    }

    async fn press(&self, file: &str, key: Key, step: Step, radio: Radio, lasts: Lasts) -> Result<(), Refusal> {
        self.transmit(OnRadio::File { name: name(file)?, key, step, radio }, lasts).await
    }

    async fn listen(&self, ears: Ears) -> Result<(), Refusal> {
        let part = ears.place().0;
        let is_later = self.with(|state| {
            if let Some(other) = state.other(part) {
                return Err(Refusal::InUse(By::App(other)));
            }
            // It begins when the signal is out.
            let is_later = state.sending.is_some();
            if is_later {
                state.ears = Some(ears);
            }
            Ok(is_later)
        })?;
        if is_later { Ok(()) } else { self.ask(Order::Listen(ears)).await.map(drop) }
    }

    fn forget_pieces(&self) {
        self.with(|state| {
            if let Use::Gathers(..) = state.lengths_are {
                state.lengths_are = Use::Nobody;
            }
        });
    }

    /// Adds a piece of a long signal to those before it. With the last one it says how long the signal is.
    async fn gather(
        &self,
        part: Part,
        piece: impl Iterator<Item = u32>,
        goes_on: bool,
    ) -> Result<Option<usize>, Refusal> {
        if !self.with(|state| matches!(state.lengths_are, Use::Gathers(gathers, _) if gathers == part)) {
            self.make_way(part).await?;
            self.with(|state| state.gather(part));
        }
        self.with(|state| {
            let Use::Gathers(_, mut count) = state.lengths_are else { return Err(Refusal::NotPossible) };
            state.lengths_are = Use::Nobody;
            for length in piece {
                *state.lengths.get_mut(count).ok_or(Refusal::NotPossible)? = length;
                count += 1;
            }
            if goes_on {
                state.lengths_are = Use::Gathers(part, count);
                return Ok(None);
            }
            if count == 0 {
                return Err(Refusal::NotPossible);
            }
            state.lengths_are = Use::Sends;
            Ok(Some(count))
        })
    }

    /// The band of the region, or only this frequency where the person lets the device go beyond that.
    fn may_send(&self, hertz: u32) -> Result<Band, Refusal> {
        self.rules.may_send(hertz).map_err(|barred| Trouble::from(barred).0)?;
        let bands = self.rules.region().map_or([None; Region::BANDS], |region| region.bands);
        let band = bands.into_iter().flatten().find(|band| (band.from..=band.to).contains(&hertz));
        let is_in_region = self.rules.limits() == Limits::Region;
        let anywhere = Band { from: hertz, to: hertz, power: MOST_POWER, duty: 100 };
        Ok(band.filter(|_| is_in_region).map_or(anywhere, self::band))
    }

    async fn frequency(&self, at: u16) -> Option<Frequency> {
        self.wait(&self.hand, |state| {
            let settings = state.settings.as_ref()?;
            Some(settings.frequencies().nth(at.into()).map(|frequency| Frequency {
                frequency,
                is_first: frequency == settings.default_frequency(),
                is_hopped: settings.hopping().any(|hopped| hopped == frequency),
            }))
        })
        .await
    }

    async fn put_preset(&self, at: u16, to: &mut Writer<'_>) {
        self.wait(&self.hand, |state| {
            let found = state.settings.as_ref()?.presets().nth(at.into());
            let found = found.and_then(|(name, preset)| Some((PresetName::new(name)?, preset)));
            to.put(found.map(|(name, _)| name));
            found.into_iter().for_each(|(_, preset)| to.put(preset));
            Some(())
        })
        .await;
    }

    async fn has(&self, radio: Radio) -> Result<bool, Refusal> {
        if radio != Radio::Outside {
            return Ok(true);
        }
        // While one of the two sends nobody can ask the other, so it is as it was before.
        if self.is_free(Part::SubGhz).is_err() {
            return Ok(self.with(|state| state.has_module));
        }
        Ok(matches!(self.ask(Order::HasModule).await?, Answer::Has(true)))
    }
}

const fn band(band: ports::Band) -> Band {
    let ports::Band { from, to, power, duty } = band;
    // The app has no number for less than 0 dBm.
    Band { from, to, power: if power < 0 { 0 } else { power as u8 }, duty }
}

fn region(region: ports::Region) -> Region {
    Region { country: region.country, bands: region.bands.map(|place| place.map(band)) }
}

/// A name that is cut would be another file.
fn name(file: &str) -> Result<Name, Refusal> {
    Name::whole(file).ok_or(Refusal::NotPossible)
}

pub(crate) fn stretched(pulse: Pulse) -> Pulse {
    Pulse::new(pulse.level(), pulse.length().max(SHORTEST))
}

/// As a number, for the room that light and radio share.
const fn packed(pulse: Pulse) -> u32 {
    pulse.length() | (matches!(pulse.level(), Level::High) as u32) << 31
}

pub(crate) const fn unpacked(number: u32) -> Pulse {
    if number >> 31 == 0 { Pulse::low(number) } else { Pulse::high(number & Pulse::LONGEST) }
}
