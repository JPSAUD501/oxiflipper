// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_infrared::Raw;
use oxiflipper_kit::{Ban, Band, By, Frequency, Part, Radio, Refusal, Region, Sent};
use oxiflipper_ports::codes::{Key, Name as PresetName, Step};
use oxiflipper_ports::{self as ports, Limits};
use oxiflipper_sandbox::{Can, Drivers};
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
    const CAN: Can = Can::AIR;

    async fn air(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let Self(air) = self;
        match ask {
            // The room for a long signal may be that of the one that goes out now.
            OnAir::SendRaw { .. } if !air.gathers(Part::Infrared) => air.make_way(Part::Infrared).await?,
            OnAir::SendPulses { .. } if !air.gathers(Part::SubGhz) => air.make_way(Part::SubGhz).await?,
            OnAir::SendRaw { .. } | OnAir::SendPulses { .. } => {}
            OnAir::Frequency { .. } | OnAir::Preset { .. } => {
                air.forget_pieces();
                air.wait(&air.hand, |state| state.settings.is_some().then_some(())).await;
            }
            _ => air.forget_pieces(),
        }
        let Some(order) = air.order(ask, to)? else { return Ok(()) };
        if let Some(part) = order.sends() {
            air.make_way(part).await?;
            air.with(|state| state.sending = Some(Out { part, cut: None }));
        }
        match air.ask(order).await? {
            Answer::Done => {}
            Answer::Strength(strength) => to.put(strength),
            Answer::Has(has) => to.put(has),
            Answer::Buttons(buttons) => to.put(buttons),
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
    /// What the one with the hardware or the files has to do for this. None is that it is done.
    fn order(&self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<Option<Order>, Refusal> {
        Ok(Some(match ask {
            OnAir::SendInfrared { message, lasts } => Order::Light(OnLight::Message(message), lasts),
            OnAir::SendRaw { carrier, lengths, lasts, goes_on } => {
                // One of no length joins the two around it, so it stays.
                let mut lengths = lengths.values().map(|length| if length == 0 { 0 } else { length.max(SHORTEST) });
                let Some(count) = self.gather(Part::Infrared, &mut lengths, goes_on)? else { return Ok(None) };
                Order::Light(OnLight::Lengths(carrier, count), lasts)
            }
            OnAir::MakeInfrared { carrier, lasts } => Order::Light(OnLight::Made(carrier), lasts),
            OnAir::ListenInfrared => return self.listen(Ears::Light),
            OnAir::ListenInfraredRaw { silence } => {
                return self.listen(Ears::RawLight { silence: silence.max(LEAST_SILENCE) });
            }
            OnAir::SendCode { code, on, lasts } => Order::Radio(OnRadio::Code(code, on), lasts),
            OnAir::SendPulses { pulses, on, lasts, goes_on } => {
                let mut pulses = pulses.values().map(|pulse| packed(stretched(pulse)));
                let Some(count) = self.gather(Part::SubGhz, &mut pulses, goes_on)? else { return Ok(None) };
                Order::Radio(OnRadio::Pulses(count, on), lasts)
            }
            OnAir::SendPacket { bytes: given, on, lasts } => {
                let mut bytes = [0; Sent::LONGEST_PACKET];
                let count = given.len();
                bytes.get_mut(..count).filter(|_| count > 0).ok_or(Refusal::NotPossible)?.copy_from_slice(given);
                Order::Radio(OnRadio::Packet { bytes, count, on }, lasts)
            }
            OnAir::MakeRadio { on, lasts } => Order::Radio(OnRadio::Made(on), lasts),
            OnAir::SendFile { file, radio, lasts } => {
                Order::Radio(OnRadio::File { name: name(file)?, key: Key::Ok, step: Step::By(1), radio }, lasts)
            }
            OnAir::PressFile { file, key, step, radio, lasts } => {
                Order::Radio(OnRadio::File { name: name(file)?, key, step, radio }, lasts)
            }
            OnAir::Buttons { file } => {
                self.is_free(Part::SubGhz)?;
                Order::Buttons(name(file)?)
            }
            OnAir::Listen { on } => return self.listen(Ears::Codes(on)),
            OnAir::ListenRaw { on, silence } => {
                return self.listen(Ears::Raw { on, silence: silence.max(LEAST_SILENCE) });
            }
            OnAir::ListenForPackets { on } => return self.listen(Ears::Packets(on)),
            OnAir::Strength { on } => {
                self.is_free(Part::SubGhz)?;
                Order::Strength(on)
            }
            // While one of the two sends nobody can ask the other, so it is as it was before.
            OnAir::Has(Radio::Outside) if self.is_free(Part::SubGhz).is_ok() => Order::HasModule,
            OnAir::Has(radio) => {
                to.put(radio != Radio::Outside || self.with(|state| state.has_module));
                return Ok(None);
            }
            OnAir::MaySend { frequency } => {
                to.put(self.may_send(frequency)?);
                return Ok(None);
            }
            OnAir::Region => {
                to.put(self.rules.region().map(region));
                return Ok(None);
            }
            OnAir::Frequency { at } => {
                to.put(self.frequency(at));
                return Ok(None);
            }
            OnAir::Preset { at } => {
                self.put_preset(at, to);
                return Ok(None);
            }
            // The timer that hears and makes the pulses has no way to a second pin.
            OnAir::Mirror(Some(_)) => return Err(Refusal::NotPossible),
            OnAir::Mirror(None) => return Ok(None),
        }))
    }

    /// Whether a signal of this part comes in pieces now.
    fn gathers(&self, part: Part) -> bool {
        self.with(|state| matches!(state.lengths_are, Use::Gathers(gathers, _) if gathers == part))
    }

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

    fn listen(&self, ears: Ears) -> Result<Option<Order>, Refusal> {
        let part = ears.place().0;
        self.with(|state| {
            if let Some(other) = state.other(part) {
                return Err(Refusal::InUse(By::App(other)));
            }
            if state.sending.is_some() {
                // It begins when the signal is out.
                state.ears = Some(ears);
                return Ok(None);
            }
            Ok(Some(Order::Listen(ears)))
        })
    }

    fn forget_pieces(&self) {
        self.with(|state| {
            if let Use::Gathers(..) = state.lengths_are {
                state.lengths_are = Use::Nobody;
            }
        });
    }

    /// Adds a piece of a long signal to those before it. With the last one it says how long the signal is.
    fn gather(
        &self,
        part: Part,
        piece: &mut dyn Iterator<Item = u32>,
        goes_on: bool,
    ) -> Result<Option<usize>, Refusal> {
        let is_first = !self.gathers(part);
        self.with(|state| {
            if is_first {
                state.gather(part);
            }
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

    fn frequency(&self, at: u16) -> Option<Frequency> {
        self.with(|state| {
            let settings = state.settings.as_ref()?;
            settings.frequencies().nth(at.into()).map(|frequency| Frequency {
                frequency,
                is_first: frequency == settings.default_frequency(),
                is_hopped: settings.hopping().any(|hopped| hopped == frequency),
            })
        })
    }

    fn put_preset(&self, at: u16, to: &mut Writer<'_>) {
        self.with(|state| {
            let found = state.settings.as_ref().and_then(|settings| settings.presets().nth(at.into()));
            let found = found.and_then(|(name, preset)| Some((PresetName::new(name)?, preset)));
            to.put(found.map(|(name, _)| name));
            found.into_iter().for_each(|(_, preset)| to.put(preset));
        });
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
