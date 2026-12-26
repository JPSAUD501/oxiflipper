// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use crate::{
    Lasts, Refusal,
    subghz::{Code, Name, Preset, Strength},
};

/// The radio for gates, remotes and sensors. It does one thing at a time: while it sends it hears nothing, and when it
/// listened before, it goes on with that afterwards.
///
/// Where nobody may send in the region of the device, whatever sends is refused with
/// [`Ban::Region`](crate::Ban::Region), whatever radio it is. To listen is free everywhere.
pub trait SubGhz {
    /// Sends one signal. It [`Sends`](crate::Nature::Sends).
    fn send(&mut self, signal: Sent<'_>, on: &Tuning, lasts: Lasts) -> Result<(), Refusal>;

    /// Sends what is in a `.sub` file, on the frequency and with the preset that it says. The name is as
    /// [`Files`](crate::Files) takes it, and the app has to have the right to read it. A code that changes each time goes
    /// on in the file, as the firmware does it. It [`Sends`](crate::Nature::Sends).
    fn send_file(&mut self, file: &str, radio: Radio, lasts: Lasts) -> Result<(), Refusal>;

    /// From now on the codes that a protocol knows come as [`News::Code`](crate::News::Code). It
    /// [`Listens`](crate::Nature::Listens), and so do the two after it.
    fn listen(&mut self, on: &Tuning) -> Result<(), Refusal>;

    /// The same with marks and pauses, as [`News::Pulses`](crate::News::Pulses), and nothing made of them. When nothing comes
    /// for `silence` microseconds it says [`News::Silence`](crate::News::Silence):
    /// [`SILENCE`](crate::subghz::SILENCE) is long enough for the codes of remotes.
    fn listen_raw(&mut self, on: &Tuning, silence: u32) -> Result<(), Refusal>;

    /// The same with packets, as [`News::Packet`](crate::News::Packet). The preset has to be one for them: see
    /// [`Sent::Packet`].
    fn listen_for_packets(&mut self, on: &Tuning) -> Result<(), Refusal>;

    /// How loud it is there right now. On the tuning that it listens to, that takes no time and it misses nothing.
    /// Anywhere else it takes about 2 ms, so a scan does a few in each [`App::wake`](crate::App::wake), and then the radio
    /// goes back to what it listened to.
    fn strength(&mut self, on: &Tuning) -> Result<Strength, Refusal>;

    /// Whether a signal may go out there, to say so before the person tries.
    fn may_send(&mut self, frequency: u32) -> Result<(), Refusal>;

    /// The frequencies that a person can choose, the standard ones and those that they added, one by one from 0. None is
    /// that there are no more.
    fn frequency(&mut self, at: usize) -> Option<Frequency>;

    /// The same for the presets, with their names.
    fn preset(&mut self, at: usize) -> Option<(Name, Preset)>;

    /// Whether this radio is there.
    fn has(&mut self, radio: Radio) -> bool;
}

/// One that a person can choose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frequency {
    /// In Hz.
    pub frequency: u32,
    /// Where a new Flipper listens.
    pub is_first: bool,
    /// Whether a receiver that goes from one to the next stops here.
    pub is_hopped: bool,
}

/// Where and how a radio listens or sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tuning {
    /// In Hz: see [`is_frequency`](crate::subghz::is_frequency).
    pub frequency: u32,
    pub preset: Preset,
    pub radio: Radio,
}

impl Tuning {
    /// With the radio that the person chose.
    pub const fn new(frequency: u32, preset: Preset) -> Self {
        Self { frequency, preset, radio: Radio::Chosen }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Radio {
    /// The one from the settings, or the one inside when that is not plugged in.
    #[default]
    Chosen,
    Inside,
    /// The one on top. When it is not there it is refused with [`Missing::Radio`](crate::Missing::Radio).
    Outside,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sent<'a> {
    /// A code of a protocol. What only the firmware knows of it, such as the key of its maker, it adds.
    Code(&'a Code),
    /// A mark is high.
    Pulses(&'a [Pulse]),
    /// Up to 60 bytes that the radio puts in a packet of its own, with a start and a checksum. The preset is a
    /// [`Preset::Custom`] that says how.
    Packet(&'a [u8]),
}

impl Sent<'_> {
    pub const LONGEST_PACKET: usize = 60;
}
