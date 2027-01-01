// SPDX-License-Identifier: GPL-3.0-only

use crate::{Ear, Emitter, Packets};
use oxiflipper_stays::Stays;

/// A radio under 1 GHz, inside the device or on a module outside. It listens or it sends, on one frequency at a time.
///
/// None of its functions waits for longer than it takes to write its registers and to see whether it locked, which is far
/// less than a frame.
pub trait Radio {
    /// Goes to a frequency, asks the chip whether it got there, and says which radio it is. It neither listens nor sends
    /// yet.
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned>;

    /// Whether the device may send there. Only the radio knows its region, and it asks itself again when it sends.
    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred>;

    /// None when nobody told the device where it is.
    fn region(&self) -> Option<Region>;

    /// What hears the pulses on the frequency that it was tuned to, and what says meanwhile how loud it is there.
    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter);

    /// Whether a radio outside answers now, also one that was plugged in after the job began. The module has power for as
    /// long as the job has the radio. It ends what the radio outside was doing.
    fn has_module(&mut self) -> bool;

    /// What sends pulses on that frequency. Its carrier is the frequency, for the whole of each wave.
    fn emitter(&mut self) -> &mut dyn Emitter;
}

/// One radio, for signals and for packets.
pub trait Air: Radio + Packets {}

impl<T: Radio + Packets> Air for T {}

pub trait Meter {
    /// In tenths of a dBm. It only means something while the radio listens, and there is none once the module outside
    /// does not answer any more.
    fn strength(&mut self) -> Option<i16>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tuning<'a> {
    pub hertz: u32,
    /// Registers of the CC1101 and their values, as a `.sub` file has them: pairs, two zeros, and the power table.
    pub registers: &'a [u8],
    pub from: Antenna,
    /// It listens without its antenna, so only what is right beside the device is loud. A module outside has no such
    /// switch, and listens as always.
    pub is_isolated: bool,
    pub copies: Copies,
}

/// Where the signal goes as well, the one that the radio hears and the one that it sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Copies {
    /// Unless somebody else has the speaker.
    pub on_speaker: bool,
    /// Pin 17 of the header, for an instrument.
    pub on_pin: bool,
}

/// Which radio to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Antenna {
    /// The one outside when it answers, and the one inside when not. One that did not answer is asked again only after a
    /// while, so a module that was just plugged in may miss one [`Radio::tune`].
    Automatic,
    Inside,
    /// Never the one inside in its place.
    Outside,
}

/// The radio that answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Used {
    Inside,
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
    /// The chip cannot listen or send with these registers.
    BadRegisters,
}

/// How far the person let the device send.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Limits {
    /// Where its region allows it.
    #[default]
    Region,
    /// In the three usual bands.
    Beyond,
    /// Wherever it can be tuned.
    Wider,
}

/// Where a country lets the device send.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Region {
    /// Two letters.
    pub country: [u8; 2],
    pub bands: [Option<Band>; Region::BANDS],
}

impl Region {
    /// The countries in Momentum's own list have at most four.
    pub const BANDS: usize = 6;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Band {
    /// In hertz, as the next one.
    pub from: u32,
    pub to: u32,
    /// In dBm. Some countries allow less than 0 in a band.
    pub power: i8,
    /// How much of the time, in percent.
    pub duty: u8,
}

/// Why it may not send.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
