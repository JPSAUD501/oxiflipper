// SPDX-License-Identifier: GPL-3.0-only

//! How a signal goes out, and where its pulses come from. The one who asks for them never waits for the app or for the card
//! longer than the signal does, and a signal is dropped wherever it is when somebody ends it.

use embassy_futures::select::{Either3, select3};
use oxiflipper_infrared::{Playback, Raw, Signal};
use oxiflipper_kit::{Ending, Lasts, Making, News, Part, Refusal};
use oxiflipper_ports::{Emitter, Sender, Stop, Unsent, codes::Player};
use oxiflipper_signal::{Carrier, Encoder, Pulse, Repeat, Source};

use crate::{
    AppAir,
    card::OnCard,
    hand::unpacked,
    parts::{Pressed, Trouble},
    state::{Cut, Hunger, OnLight},
};

/// How long the app has for its first pulses, in milliseconds. Nothing goes out meanwhile.
const FIRST: u64 = 1_000;
/// How long it has for those after them. When it was asked less than [`Making::ENOUGH`] was left, so by then there is a
/// hole in the signal.
const NEXT: u64 = Making::ENOUGH as u64 / 1_000 + 20;

/// How a signal ended.
pub(crate) enum End {
    Whole,
    Cut(Cut),
    /// The hardware did not get its pulses, or does not send any more.
    Late,
    /// It was as long as a signal may be.
    TooLong,
    Refused(Refusal),
}

impl End {
    /// What the app hears of it. None is that it knows. `why` is for the two where only the hardware can say it.
    pub fn told(self, part: Part, why: Refusal) -> Option<News<'static>> {
        let ending = match self {
            Self::Whole => Ending::Whole,
            Self::Cut(Cut::App) => return None,
            Self::Cut(Cut::Person) => Ending::Stopped,
            Self::Late | Self::TooLong => Ending::Refused(why),
            Self::Refused(refusal) => Ending::Refused(refusal),
        };
        Some(News::Ended(part, ending))
    }
}

/// How often it goes out, when its protocol wants it so many times.
pub(crate) fn times(lasts: Lasts, least: u32) -> u32 {
    if let Lasts::Times(times) = lasts { least.saturating_mul(u32::from(times).max(1)) } else { least }
}

impl AppAir<'_> {
    /// Whether another round begins after the ones that there are at least.
    pub(crate) fn goes_on(&self, lasts: Lasts) -> bool {
        match lasts {
            Lasts::Once | Lasts::Times(_) => false,
            Lasts::WhileHeld => self.with(|state| state.is_down),
            Lasts::UntilStopped => true,
        }
    }

    /// Waits until somebody ends the signal.
    pub(crate) async fn cut(&self) -> Cut {
        self.wait(&self.runner, |state| state.sending.as_ref().map_or(Some(Cut::App), |out| out.cut)).await
    }

    /// Sends all that the source has, for so many milliseconds at most.
    pub(crate) async fn play(
        &self,
        emitter: &mut dyn Emitter,
        carrier: Carrier,
        source: &mut Pulses<'_, '_, '_>,
        most: u64,
    ) -> End {
        // The emitter rests when this is dropped, so nobody has to tell it.
        let stop = Stop::new();
        let mut sender = Sender::new(emitter, &Pressed, &stop);
        match select3(self.cut(), sender.play(carrier, source), self.clock.sleep(most)).await {
            Either3::First(cut) => End::Cut(cut),
            Either3::Second(Ok(())) => End::Whole,
            Either3::Second(Err(Unsent::Source(error))) => End::Refused(error.0),
            Either3::Second(Err(Unsent::Late | Unsent::Stopped)) => End::Late,
            Either3::Third(()) => End::TooLong,
        }
    }

    pub(crate) async fn play_light(
        &self,
        emitter: &mut dyn Emitter,
        what: OnLight,
        is_toggled: bool,
        lasts: Lasts,
        most: u64,
    ) -> End {
        let goes_on = || self.goes_on(lasts);
        let (signal, mut known, mut kept);
        let (carrier, mut pulses) = match what {
            OnLight::Message(message) => {
                signal = Signal::Known(message);
                known = Repeat::new(signal.play(is_toggled), times(lasts, signal.least_sends()), goes_on);
                (signal.carrier(), Pulses::Known(&mut known))
            }
            OnLight::Lengths(carrier, count) => {
                kept = Repeat::new(KeptLight::new(self, count), times(lasts, 1), goes_on);
                (carrier, Pulses::Known(&mut kept))
            }
            OnLight::Made(carrier) => (carrier, Pulses::Made(Made::new(self, Part::Infrared, lasts))),
        };
        self.play(emitter, carrier, &mut pulses, most).await
    }
}

/// Where the pulses of a signal come from. All of them go the same way out.
pub(crate) enum Pulses<'s, 'a, 'p> {
    Known(&'s mut dyn Iterator<Item = Pulse>),
    Made(Made<'s, 'a>),
    Card(Player<OnCard<'s, 'p>>),
}

impl Source for Pulses<'_, '_, '_> {
    type Error = Trouble;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Trouble> {
        match self {
            Self::Known(known) => Ok(pulses.iter_mut().zip(known).map(|(place, pulse)| *place = pulse).count()),
            Self::Made(made) => made.fill(pulses).await,
            Self::Card(player) => player.fill(pulses).await,
        }
    }
}

/// The lengths of light that the app gave, which stay where they are.
struct KeptLight<'h, 'a> {
    air: &'h AppAir<'a>,
    count: usize,
    silence: u32,
    step: usize,
}

impl<'h, 'a> KeptLight<'h, 'a> {
    fn new(air: &'h AppAir<'a>, count: usize) -> Self {
        let mut kept = Self { air, count, silence: 0, step: 0 };
        // The carrier says nothing of where it is.
        let any = Raw::new(Carrier { frequency: 38_000, duty: 330_000 }, &[1]).map(|raw| Signal::Raw(raw).play(false));
        if let Some(Playback::Raw { silence, .. }) = any {
            kept.silence = silence;
        }
        kept
    }

    fn with<T>(&mut self, act: impl FnOnce(&mut Playback<'_>) -> T) -> T {
        self.air.with(|state| {
            let lengths = state.lengths.get(..self.count).unwrap_or_default();
            let mut playback = Playback::Raw { lengths, silence: self.silence, step: self.step };
            let done = act(&mut playback);
            if let Playback::Raw { silence, step, .. } = playback {
                (self.silence, self.step) = (silence, step);
            }
            done
        })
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

/// The same for pulses.
pub(crate) struct KeptPulses<'h, 'a> {
    air: &'h AppAir<'a>,
    count: usize,
    at: usize,
}

impl<'h, 'a> KeptPulses<'h, 'a> {
    pub const fn new(air: &'h AppAir<'a>, count: usize) -> Self {
        Self { air, count, at: 0 }
    }
}

impl Iterator for KeptPulses<'_, '_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let number = self.air.with(|state| state.lengths.get(..self.count)?.get(self.at).copied())?;
        self.at += 1;
        Some(unpacked(number))
    }
}

impl Encoder for KeptPulses<'_, '_> {
    fn again(&mut self) {
        self.at = 0;
    }
}

/// The pulses of a signal that the app makes while it goes out.
pub(crate) struct Made<'h, 'a> {
    air: &'h AppAir<'a>,
    part: Part,
    lasts: Lasts,
    making: Making,
    /// Where the next one is of what the app gave last, which is in [`State::given`](crate::state::State::given).
    at: usize,
    count: usize,
    is_first: bool,
}

impl<'h, 'a> Made<'h, 'a> {
    pub const fn new(air: &'h AppAir<'a>, part: Part, lasts: Lasts) -> Self {
        Self { air, part, lasts, making: Making::new(), at: 0, count: 0, is_first: true }
    }

    /// Whoever sends asks for a pulse when so little is left that the app has to give more now.
    async fn ask(&mut self) -> Result<(), Trouble> {
        self.air.hunger(self.part, self.making.room(0).unwrap_or(1));
        let patience = if core::mem::replace(&mut self.is_first, false) { FIRST } else { NEXT };
        let (air, is_held) = (self.air, self.lasts == Lasts::WhileHeld);
        let given = || {
            air.wait(&air.runner, move |state| match state.hunger {
                Hunger::Given(count) => {
                    state.hunger = Hunger::None;
                    Some(count)
                }
                // The key came up, and it is only for as long as that is down.
                _ if is_held && !state.is_down => Some(0),
                _ => None,
            })
        };
        self.count = air.clock.within(patience, given).await.ok_or(Trouble(Refusal::NotPossible))?;
        self.at = 0;
        air.with(|state| self.making.gave(state.given.get(..self.count).unwrap_or_default()));
        Ok(())
    }

    async fn fill(&mut self, into: &mut [Pulse]) -> Result<usize, Trouble> {
        if self.at >= self.count {
            self.ask().await?;
        }
        let count = self.air.with(|state| {
            let left = state.given.get(self.at..self.count).unwrap_or_default();
            into.iter_mut().zip(left).map(|(place, pulse)| *place = *pulse).count()
        });
        self.at += count;
        Ok(count)
    }
}
