// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use crate::{
    Lasts, Pin, Refusal,
    subghz::{Code, Key, Name, Preset, Step, Strength, real_frequency},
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

    /// The same with packets, as [`News::Packet`](crate::News::Packet), with a preset for them: see [`Sent::Packet`].
    fn listen_for_packets(&mut self, on: &Tuning) -> Result<(), Refusal>;

    /// How loud it is there right now. On the tuning that it listens to, that takes no time and it misses nothing.
    /// Anywhere else it takes about 2 ms, so a scan does a few in each [`App::wake`](crate::App::wake), and then the radio
    /// goes back to what it listened to.
    fn strength(&mut self, on: &Tuning) -> Result<Strength, Refusal>;

    /// The band in which a signal may go out there, to say so before the person tries. The refusal tells a frequency where
    /// nobody may send, [`Ban::Region`](crate::Ban::Region), from one that has to rest,
    /// [`Ban::Airtime`](crate::Ban::Airtime), and from one that the radio does not have.
    fn may_send(&mut self, frequency: u32) -> Result<Band, Refusal>;

    /// The frequencies that a person can choose, the standard ones and those that they added, one by one from 0. None is
    /// that there are no more.
    fn frequency(&mut self, at: usize) -> Option<Frequency>;

    /// The same for the presets, with their names.
    fn preset(&mut self, at: usize) -> Option<(Name, Preset)>;

    /// Whether this radio is there.
    fn has(&mut self, radio: Radio) -> bool;

    /// Where the device is. None is that nobody told it, and then it sends nowhere. Only the person can change that, in the
    /// settings of the device.
    fn region(&mut self) -> Option<Region>;

    /// Sends a signal that the app makes while it goes out, piece by piece, with [`App::pulses`](crate::App::pulses). It is
    /// for one that has no end, or is longer than [`Sent::LONGEST_PULSES`]. The app ends it, and with [`Lasts::WhileHeld`]
    /// so does the key as it comes up. It [`Sends`](crate::Nature::Sends).
    fn send_made(&mut self, on: &Tuning, lasts: Lasts) -> Result<(), Refusal>;

    /// The buttons that the remote in this file has besides the one that was saved, by the key that stands for each. The
    /// name is as for [`send_file`](Self::send_file), and it takes the same right.
    fn buttons(&mut self, file: &str) -> Result<Buttons, Refusal>;

    /// The same as [`send_file`](Self::send_file), as if this other button of the remote was pressed, and with its counter
    /// this far on, for this one time. [`Key::Ok`] is the button that was saved, and `Step::By(1)` what a remote does. The
    /// file goes on from the new counter, and keeps its button. [`buttons`](Self::buttons) says which there are, and all
    /// others are [`Refusal::NotPossible`].
    fn press_file(&mut self, file: &str, key: Key, step: Step, radio: Radio, lasts: Lasts) -> Result<(), Refusal>;

    /// From now on all that the radio hears and sends as pulses also comes out of this pin, high for a mark, for whoever
    /// looks at it with an instrument. None ends that. It drives the pin, so it takes
    /// [`Right::Pins`](crate::Right::Pins) too, and [`Serves`](crate::Nature::Serves): the pin is one of
    /// [`Part::Pins`](crate::Part::Pins), and ends with it.
    fn mirror(&mut self, pin: Option<Pin>) -> Result<(), Refusal>;
}

/// Where a country lets the device send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// Two letters.
    pub country: [u8; 2],
    pub bands: [Option<Band>; Self::BANDS],
}

impl Region {
    /// The countries in Momentum's own list have at most four.
    pub const BANDS: usize = 6;

    /// The letters of the country.
    pub fn name(&self) -> &str {
        str::from_utf8(&self.country).unwrap_or("??")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    /// In Hz, as the next one, which is still in it.
    pub from: u32,
    pub to: u32,
    /// How loud a signal may be there, in dBm.
    pub power: u8,
    /// For how much of the time, in percent.
    pub duty: u8,
}

/// Which keys of the device stand for a button of a remote.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Buttons(u8);

impl Buttons {
    pub const NONE: Self = Self(0);

    pub const fn with(self, key: Key) -> Self {
        Self(self.0 | 1 << key as u8)
    }

    pub const fn has(self, key: Key) -> bool {
        self.0 & 1 << key as u8 != 0
    }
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

    /// What the radio is really tuned to, in Hz. It is less than 400 Hz away.
    pub const fn real_frequency(&self) -> u32 {
        real_frequency(self.frequency)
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
    /// A mark is high. A longer one goes out with [`SubGhz::send_made`].
    Pulses(&'a [Pulse]),
    /// Up to 60 bytes that the radio puts in a packet of its own, with a start and a checksum. The preset says how:
    /// [`Preset::GFSK_9K99`], [`Preset::MSK_99K`], or a [`Preset::Custom`] that [`is_for_packets`](Preset::is_for_packets).
    Packet(&'a [u8]),
}

impl Sent<'_> {
    pub const LONGEST_PULSES: usize = 1024;
    pub const LONGEST_PACKET: usize = 60;
}
