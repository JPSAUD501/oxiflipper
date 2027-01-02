// SPDX-License-Identifier: GPL-3.0-only

//! How a signal goes out, and where its pulses come from. The one who asks for them never waits for the app or for the card
//! longer than the signal does, and a signal is dropped wherever it is when somebody ends it.

use embassy_futures::select::{Either3, select3};
use oxiflipper_kit::{Ban, Ending, Lasts, Making, Missing, Part, Refusal};
use oxiflipper_ports::{Emitter, Sender, Stop, Unsent, Used};
use oxiflipper_signal::{Carrier, Encoder, Level, Pulse, Repeat, Source};

use crate::{
    Rules,
    desk::Desk,
    parts::{Air as Chip, Pressed, Trouble},
    state::{Cut, Hunger, Over},
};

/// How long the app has for its first pulses, in milliseconds. Nothing goes out meanwhile.
const FIRST: u64 = 1_000;
/// How long it has for those after them. When it was asked less than [`Making::ENOUGH`] was left, so by then there is a
/// hole in the signal.
const NEXT: u64 = Making::ENOUGH as u64 / 1_000 + 20;

/// What the app hears when it was on the air for all of [`LONGEST`](crate::LONGEST). After a minute it has all of that
/// again.
pub(crate) const TIME_UP: Refusal = Refusal::NotAllowed(Ban::Airtime { minutes: 1 });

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
    pub fn told(self, part: Part, why: Refusal) -> Option<Over> {
        let ending = match self {
            Self::Whole => Ending::Whole,
            Self::Cut(Cut::App) => return None,
            Self::Cut(Cut::Person) => Ending::Stopped,
            Self::Late | Self::TooLong => Ending::Refused(why),
            Self::Refused(refusal) => Ending::Refused(refusal),
        };
        Some(Over::Ended(part, ending))
    }
}

/// It is out, or as much of it as there will ever be, and the app hears why.
pub(crate) fn finish(desk: &Desk<'_>, radio: &mut dyn Chip, end: End, (used, hertz): (Used, u32), rules: &dyn Rules) {
    let now = desk.clock.now();
    desk.air.with(|state| state.budget.spend(now));
    let why = match end {
        End::TooLong => TIME_UP,
        End::Late => match radio.may_send(hertz, rules.limits()) {
            Err(barred) => Trouble::from(barred).0,
            Ok(()) if used == Used::Outside && !radio.has_module() => {
                desk.air.with(|state| state.has_module = false);
                return desk.air.lose(Part::SubGhz, Refusal::Missing(Missing::Radio));
            }
            Ok(()) => Refusal::NotPossible,
        },
        _ => Refusal::NotPossible,
    };
    desk.air.finish(end.told(Part::SubGhz, why));
}

/// How often it goes out, when its protocol wants it so many times.
pub(crate) fn times(lasts: Lasts, least: u32) -> u32 {
    if let Lasts::Times(times) = lasts { least.saturating_mul(u32::from(times).max(1)) } else { least }
}

impl Desk<'_> {
    /// Whether another round begins after the ones that there are at least.
    pub(crate) fn goes_on(&self, lasts: Lasts) -> bool {
        match lasts {
            Lasts::Once | Lasts::Times(_) => false,
            Lasts::WhileHeld => self.air.with(|state| state.is_down),
            Lasts::UntilStopped => true,
        }
    }

    /// The signal so many times, and then for as long as it is wanted.
    pub(crate) fn repeat<I: Encoder>(&self, encoder: I, times: u32, lasts: Lasts) -> Repeat<I, impl FnMut() -> bool> {
        Repeat::new(encoder, times, move || self.goes_on(lasts))
    }

    /// How long the next signal may be, in milliseconds.
    pub(crate) fn time_left(&self) -> Result<u64, Trouble> {
        let now = self.clock.now();
        self.air.with(|state| state.budget.left(now)).ok_or(Trouble(TIME_UP))
    }

    /// Waits until somebody ends the signal.
    pub(crate) async fn cut(&self) -> Cut {
        self.wait(&self.air.runner, |state| state.sending.as_ref().map_or(Some(Cut::App), |out| out.cut)).await
    }

    /// Sends all that the source has, for so many milliseconds at most.
    pub(crate) async fn play<C: Source<Error = Trouble>>(
        &self,
        emitter: &mut dyn Emitter,
        carrier: Carrier,
        source: &mut Pulses<'_, '_, C>,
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
}

/// Where the pulses of a signal come from. All of them go the same way out.
pub(crate) enum Pulses<'s, 'a, C> {
    Known(&'s mut dyn Iterator<Item = Pulse>),
    Made(Made<'s, 'a>),
    Card(C),
}

/// For a driver that plays nothing from the card.
pub(crate) enum NoCard {}

impl Source for NoCard {
    type Error = Trouble;

    async fn fill(&mut self, _: &mut [Pulse]) -> Result<usize, Trouble> {
        match *self {}
    }
}

impl<C: Source<Error = Trouble>> Source for Pulses<'_, '_, C> {
    type Error = Trouble;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Trouble> {
        match self {
            Self::Known(known) => Ok(pulses.iter_mut().zip(known).map(|(place, pulse)| *place = pulse).count()),
            Self::Made(made) => made.fill(pulses).await,
            Self::Card(card) => card.fill(pulses).await,
        }
    }
}

/// The pulses that the app gave, which stay where they are.
pub(crate) struct KeptPulses<'h, 'a> {
    desk: &'h Desk<'a>,
    count: usize,
    at: usize,
}

impl<'h, 'a> KeptPulses<'h, 'a> {
    pub const fn new(desk: &'h Desk<'a>, count: usize) -> Self {
        Self { desk, count, at: 0 }
    }
}

impl Iterator for KeptPulses<'_, '_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let number = *self.desk.room.borrow().lengths.get(..self.count)?.get(self.at)?;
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
    desk: &'h Desk<'a>,
    part: Part,
    lasts: Lasts,
    making: Making,
    /// Where the next one is of what the app gave last, which is in the room of the desk.
    at: usize,
    count: usize,
    is_first: bool,
}

impl<'h, 'a> Made<'h, 'a> {
    pub const fn new(desk: &'h Desk<'a>, part: Part, lasts: Lasts) -> Self {
        Self { desk, part, lasts, making: Making::new(), at: 0, count: 0, is_first: true }
    }

    /// Whoever sends asks for a pulse when so little is left that the app has to give more now.
    async fn ask(&mut self) -> Result<(), Trouble> {
        self.desk.air.hunger(self.part, self.making.room(0).unwrap_or(1));
        let patience = if core::mem::replace(&mut self.is_first, false) { FIRST } else { NEXT };
        let (desk, is_held) = (self.desk, self.lasts == Lasts::WhileHeld);
        let given = || {
            desk.wait(&desk.air.runner, move |state| match state.hunger {
                Hunger::Given(count) => {
                    state.hunger = Hunger::None;
                    Some(count)
                }
                // The key came up, and it is only for as long as that is down.
                _ if is_held && !state.is_down => Some(0),
                _ => None,
            })
        };
        self.count = desk.clock.within(patience, given).await.ok_or(Trouble(Refusal::NotPossible))?;
        self.at = 0;
        self.making.gave(desk.room.borrow().given.get(..self.count).unwrap_or_default());
        Ok(())
    }

    async fn fill(&mut self, into: &mut [Pulse]) -> Result<usize, Trouble> {
        if self.at >= self.count {
            self.ask().await?;
        }
        let room = self.desk.room.borrow();
        let left = room.given.get(self.at..self.count).unwrap_or_default();
        let count = into.iter_mut().zip(left).map(|(place, pulse)| *place = *pulse).count();
        self.at += count;
        Ok(count)
    }
}

/// As a number, for the room that light and radio share the form of.
pub(crate) const fn packed(pulse: Pulse) -> u32 {
    pulse.length() | (matches!(pulse.level(), Level::High) as u32) << 31
}

const fn unpacked(number: u32) -> Pulse {
    if number >> 31 == 0 { Pulse::low(number) } else { Pulse::high(number & Pulse::LONGEST) }
}
