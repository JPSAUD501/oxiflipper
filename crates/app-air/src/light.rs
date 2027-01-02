// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embassy_futures::join::join;
use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_infrared::{self as infrared, Playback, Raw, Signal};
use oxiflipper_kit::{Lasts, Part, Refusal};
use oxiflipper_ports::{Antenna, Ear, Emitter};
use oxiflipper_sandbox::{Can, Window};
use oxiflipper_signal::{Carrier, Decoder as _, Encoder, Level, Pulse, Repeat};

use crate::{
    LONGEST, Parts,
    desk::{Desk, Does, Room},
    hear::{Hearing, Raws},
    parts::SHORTEST,
    pulses::{End, Made, NoCard, Pulses, times},
    state::{Answer, Ears, Fresh, OnLight, Order, State, Task, Use},
};

/// Fewer lengths than this are light from somewhere else, and no remote (Assumed).
const FEWEST: usize = 4;

/// The driver of the infrared light, both ways.
pub struct Light;

impl Does for Light {
    const CAN: Can = Can::LIGHT;

    fn order(desk: &Desk<'_>, ask: OnAir<'_>, _: &mut Writer<'_>) -> Result<Option<Order>, Refusal> {
        if let Some(ears) = Ears::of(&ask) {
            return desk.listen(ears);
        }
        Ok(Some(match ask {
            OnAir::SendInfrared { message, lasts } => Order::Light(OnLight::Message(message), lasts),
            OnAir::SendRaw { carrier, lengths, lasts, goes_on } => {
                // One of no length joins the two around it, so it stays.
                let mut lengths = lengths.values().map(|length| if length == 0 { 0 } else { length.max(SHORTEST) });
                let Some(count) = desk.gather(&mut lengths, goes_on)? else { return Ok(None) };
                Order::Light(OnLight::Lengths(carrier, count), lasts)
            }
            OnAir::MakeInfrared { carrier, lasts } => Order::Light(OnLight::Made(carrier), lasts),
            _ => return Err(Refusal::NotPossible),
        }))
    }
}

impl Light {
    /// It goes on for as long as the app is open, also while that is busy or hangs.
    pub async fn serve(desk: &Desk<'_>, window: &Window, parts: &mut impl Parts) -> Infallible {
        join(desk.serve::<Self>(window), Self::run(desk, parts)).await.0
    }

    /// Does all that takes the light, and has it for no longer than there is something to do.
    pub async fn run(desk: &Desk<'_>, parts: &mut impl Parts) -> Infallible {
        loop {
            let chosen = Antenna::Inside;
            desk.wait(&desk.air.runner, |state| state.wish(Can::LIGHT, chosen)).await;
            if let Err(refusal) = parts.light(async |ear, emitter| on_light(desk, ear, emitter).await).await {
                desk.air.lose(Part::Infrared, refusal);
            }
        }
    }
}

async fn on_light(desk: &Desk<'_>, ear: &mut dyn Ear, emitter: &mut dyn Emitter) {
    loop {
        match desk.task::<Light>(Antenna::Inside, Antenna::Inside).await {
            Task::Leave => return,
            Task::Listen(ears) => {
                let hearing: &mut dyn Hearing = match ears {
                    Ears::RawLight { silence } => &mut Raws { silence },
                    _ => &mut LightHearing::default(),
                };
                // Only a radio can be gone.
                let _ = desk.hear(Part::Infrared, ear, None, None, hearing).await;
            }
            Task::Do(Order::Light(what, lasts)) => {
                desk.air.answer(Ok(Answer::Done));
                let is_toggled = desk.air.with(|state| {
                    state.is_toggled = !state.is_toggled;
                    state.is_toggled
                });
                let end = play(desk, emitter, what, is_toggled, lasts).await;
                desk.air.finish(end.told(Part::Infrared, Refusal::NotPossible));
            }
            Task::Do(Order::Listen(ears)) => desk.begin(ears),
            Task::Do(_) => desk.air.answer(Err(Refusal::NotPossible)),
        }
    }
}

async fn play(desk: &Desk<'_>, emitter: &mut dyn Emitter, what: OnLight, is_toggled: bool, lasts: Lasts) -> End {
    let goes_on = || desk.goes_on(lasts);
    let (signal, mut known, mut kept);
    let (carrier, mut pulses) = match what {
        OnLight::Message(message) => {
            signal = Signal::Known(message);
            known = Repeat::new(signal.play(is_toggled), times(lasts, signal.least_sends()), goes_on);
            (signal.carrier(), Pulses::Known(&mut known))
        }
        OnLight::Lengths(carrier, count) => {
            kept = Repeat::new(KeptLight::new(desk, count), times(lasts, 1), goes_on);
            (carrier, Pulses::Known(&mut kept))
        }
        OnLight::Made(carrier) => (carrier, Pulses::<NoCard>::Made(Made::new(desk, Part::Infrared, lasts))),
    };
    desk.play(emitter, carrier, &mut pulses, LONGEST).await
}

/// The lengths of light that the app gave, which stay where they are.
struct KeptLight<'h, 'a> {
    desk: &'h Desk<'a>,
    count: usize,
    silence: u32,
    step: usize,
}

impl<'h, 'a> KeptLight<'h, 'a> {
    fn new(desk: &'h Desk<'a>, count: usize) -> Self {
        let mut kept = Self { desk, count, silence: 0, step: 0 };
        // The carrier says nothing of where it is.
        let any = Raw::new(Carrier { frequency: 38_000, duty: 330_000 }, &[1]).map(|raw| Signal::Raw(raw).play(false));
        if let Some(Playback::Raw { silence, .. }) = any {
            kept.silence = silence;
        }
        kept
    }

    fn with<T>(&mut self, act: impl FnOnce(&mut Playback<'_>) -> T) -> T {
        let room = self.desk.room.borrow();
        let lengths = room.lengths.get(..self.count).unwrap_or_default();
        let mut playback = Playback::Raw { lengths, silence: self.silence, step: self.step };
        let done = act(&mut playback);
        if let Playback::Raw { silence, step, .. } = playback {
            (self.silence, self.step) = (silence, step);
        }
        done
    }
}

impl Iterator for KeptLight<'_, '_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.with(|playback| playback.next())
    }
}

impl Encoder for KeptLight<'_, '_> {
    fn again(&mut self) {
        self.with(|playback| playback.again());
    }
}

/// The signal that is heard now, as a remote may have sent it.
#[derive(Default)]
struct LightHearing {
    decoder: infrared::Decoder,
    /// A protocol read what was heard since the last silence.
    is_known: bool,
    /// How many lengths there were since then, also when there is no room for them.
    heard: usize,
    /// Some of it came too fast, so nothing counts until the next silence.
    is_lost: bool,
}

impl Hearing for LightHearing {
    fn silence_after(&mut self) -> u32 {
        infrared::SILENCE
    }

    fn hear(&mut self, pulse: Pulse, state: &mut State, room: &mut Room<'_>) -> Option<Fresh> {
        let is_silence = pulse.level() == Level::Low && pulse.length() > infrared::SILENCE;
        let ended = if is_silence { self.silence(state) } else { None };
        if self.is_lost {
            return ended;
        }
        let found = self.decoder.feed(pulse);
        self.is_known |= found.is_some();
        // A signal begins with light.
        if !is_silence && (self.heard > 0 || pulse.level() == Level::High) {
            catch(state, room, self.heard, pulse.length());
            self.heard += 1;
        }
        ended.or(found.map(|found| Fresh::Message(found.message)))
    }

    fn silence(&mut self, state: &mut State) -> Option<Fresh> {
        if core::mem::take(&mut self.is_lost) {
            return None;
        }
        let found = self.decoder.silence();
        let is_known = core::mem::take(&mut self.is_known) || found.is_some();
        let heard = core::mem::take(&mut self.heard);
        if is_known || heard < FEWEST {
            state.free(|is| is == Use::Catches);
            return found.map(|found| Fresh::Message(found.message));
        }
        let is_whole = heard <= Raw::MOST && state.lengths_are == Use::Catches;
        Some(if is_whole { Fresh::Lengths(heard) } else { Fresh::Broken(Part::Infrared) })
    }

    fn lose(&mut self) {
        self.decoder.reset();
        (self.is_known, self.heard, self.is_lost) = (false, 0, true);
    }
}

/// Keeps one more length of light, while nobody else has the room.
fn catch(state: &mut State, room: &mut Room<'_>, at: usize, length: u32) {
    if at == 0 && state.lengths_are == Use::Nobody {
        state.lengths_are = Use::Catches;
    }
    if state.lengths_are == Use::Catches
        && let Some(place) = room.lengths.get_mut(at)
    {
        *place = length;
    }
}
