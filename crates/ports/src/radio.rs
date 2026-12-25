// SPDX-License-Identifier: GPL-3.0-only

use crate::{Ear, Emitter};

/// A radio under 1 GHz, inside the device or on a module outside. It listens or it sends, on one frequency at a time.
///
/// None of its functions waits for longer than it takes to write its registers and to see whether it locked, which is far
/// less than a frame.
pub trait Radio {
    /// Goes to a frequency, and asks the chip whether it got there. It neither listens nor sends yet.
    fn tune(&mut self, to: &Tuning<'_>) -> Result<(), Untuned>;

    /// Whether the device may send there. Only the radio knows its region, and it asks itself again when it sends.
    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred>;

    /// How loud it is there now, in tenths of a dBm, while it listens.
    fn strength(&mut self) -> i16;

    /// What hears the pulses on the frequency that it was tuned to.
    fn ear(&mut self) -> &mut dyn Ear;

    /// What sends pulses on that frequency. Its carrier is the frequency, for the whole of each wave.
    fn emitter(&mut self) -> &mut dyn Emitter;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tuning<'a> {
    pub hertz: u32,
    /// Registers of the CC1101 and their values, as a `.sub` file has them: pairs, two zeros, and the power table.
    pub registers: &'a [u8],
    pub from: Antenna,
}

/// Which radio to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Antenna {
    /// The one outside when it answers, and the one inside when not.
    Automatic,
    Inside,
    /// Never the one inside in its place.
    Outside,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Untuned {
    /// The module outside was asked for and does not answer.
    NoModule,
    /// It did not lock, or did not answer at all.
    NoRadio,
    /// No radio of this kind reaches it.
    OutOfReach,
}

/// How far the person let the device send.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Limits {
    /// Where its region allows it.
    #[default]
    Region,
    /// In the three usual bands.
    Beyond,
    /// Wherever it can be tuned.
    Wider,
}

/// Why it may not send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Barred {
    /// The region does not allow it there.
    Region,
    /// It is outside of the three usual bands.
    Usual,
    /// Nobody told the device where it is.
    NoRegion,
    OutOfReach,
    /// The region allows only so much of an hour. In so many minutes there is some again.
    TimeUp {
        minutes: u8,
    },
}
