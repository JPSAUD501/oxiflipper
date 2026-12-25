// SPDX-License-Identifier: GPL-3.0-only

//! The KT0803K and the KT0803L, small transmitters for FM.
//!
//! Its registers are from the datasheets of KT Micro (KT0803K and KT0803L, revision 1.3). The regions are those of the
//! FM Transmitter of Momentum, by goosedev72, which writes the frequency where the chip does not have it, so there
//! the module stays where it was.
//!
//! The chip sends as soon as it has power, on a channel of its own. So the first thing that the driver does is to turn
//! its amplifier off, and it turns it on only after [`Transmitter::start`].

use core::ops::RangeInclusive;

use crate::bus::whole;
use crate::{Chip, Failed, Step};

const ADDRESS: u8 = 0x3E;
const REST: u32 = 200_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    Europe,
    Americas,
    Japan,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    /// The module is there, and silent.
    Silent,
    /// It sends on this frequency, in kHz.
    Sending(u32),
    /// Nobody answers. When it is back it is silent until it is started again.
    Missing,
}

pub struct Transmitter {
    region: Region,
    /// None is silent.
    khz: Option<u32>,
    /// The register of the amplifier as it was found.
    amplifier: u8,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// Reads the register of the amplifier, and turns it off.
    Hush,
    Off(u8),
    /// Of the frequency, the part in register 2, then the one in register 1, and then most of it in register 0. In the
    /// first two there is more, which stays as it was.
    LowRead,
    Low(u8),
    HighRead,
    High(u8),
    Middle,
    On,
    Rest,
    Check,
    Again,
}

/// The amplifier has no power.
const NO_AMPLIFIER: u8 = 0x20;

impl Region {
    pub const ALL: [Self; 3] = [Self::Europe, Self::Americas, Self::Japan];

    /// In kHz.
    pub const fn band(self) -> RangeInclusive<u32> {
        match self {
            Self::Europe => 87_500..=108_000,
            Self::Americas => 88_000..=108_000,
            Self::Japan => 76_000..=95_000,
        }
    }

    /// How far the stations are from each other, in kHz.
    pub const fn step(self) -> u32 {
        match self {
            Self::Europe | Self::Japan => 100,
            Self::Americas => 200,
        }
    }

    /// The nearest frequency of the band.
    pub const fn within(self, khz: u32) -> u32 {
        let band = self.band();
        if khz < *band.start() {
            *band.start()
        } else if khz > *band.end() {
            *band.end()
        } else {
            khz
        }
    }
}

/// The channels are 50 kHz apart, from zero.
const fn channel(khz: u32) -> u16 {
    ((khz + 25) / 50) as u16
}

impl Transmitter {
    /// Silent, and it makes the module silent.
    pub const fn new(region: Region) -> Self {
        Self { region, khz: None, amplifier: 0, at: At::Hush }
    }

    /// Sends on this frequency, or on the nearest one of the band.
    pub const fn start(&mut self, khz: u32) {
        self.khz = Some(self.region.within(khz));
        // Silent while it moves, so that it does not go over other channels.
        self.at = At::Hush;
    }

    pub const fn stop(&mut self) {
        self.khz = None;
        self.at = At::Hush;
    }

    fn channel(&self) -> u16 {
        self.khz.map_or(0, channel)
    }
}

impl Chip for Transmitter {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(ADDRESS)
    }

    fn step(&self) -> Step {
        let [high, middle] = (self.channel() >> 1).to_be_bytes();
        match self.at {
            At::Hush => Step::ask(0x0B, 1),
            At::Off(kept) => Step::write([0x0B, kept | NO_AMPLIFIER]),
            At::LowRead => Step::ask(0x02, 1),
            At::Low(kept) => {
                let half = if self.channel() & 1 == 1 { 0x80 } else { 0 };
                // How much the high tones are raised: by 50 us, or by 75 us in the Americas. The datasheet has Japan
                // with them. The ITU has it with Europe (Recommendation BS.450).
                let emphasis = if self.region == Region::Americas { 0 } else { 0x01 };
                Step::write([0x02, kept & !0x81 | half | emphasis])
            }
            At::HighRead => Step::ask(0x01, 1),
            At::High(kept) => Step::write([0x01, kept & !0x07 | high]),
            At::Middle => Step::write([0x00, middle]),
            At::On => Step::write([0x0B, self.amplifier & !NO_AMPLIFIER]),
            At::Rest | At::Again => Step::Wait(REST),
            At::Check if self.khz.is_some() => Step::ask(0x00, 1),
            At::Check => Step::ask(0x0B, 1),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        let Ok(bytes) = answer else {
            self.khz = None;
            self.at = At::Again;
            return Some(Fact::Missing);
        };
        let byte = whole(Ok(bytes)).map(u8::from_be_bytes).unwrap_or_default();
        self.at = match self.at {
            At::Hush => {
                self.amplifier = byte;
                At::Off(byte)
            }
            At::Off(_) if self.khz.is_some() => At::LowRead,
            At::Off(_) => {
                self.at = At::Rest;
                return Some(Fact::Silent);
            }
            At::LowRead => At::Low(byte),
            At::Low(_) => At::HighRead,
            At::HighRead => At::High(byte),
            At::High(_) => At::Middle,
            At::Middle => At::On,
            At::On => {
                self.at = At::Rest;
                return self.khz.map(Fact::Sending);
            }
            At::Rest => At::Check,
            // On another channel, or turned on without being told to: it lost its power, came back, and sends by itself.
            At::Check if self.khz.is_some() && byte != (self.channel() >> 1) as u8 => {
                self.khz = None;
                At::Hush
            }
            At::Check if self.khz.is_none() && byte & NO_AMPLIFIER == 0 => At::Hush,
            At::Check => At::Rest,
            At::Again => At::Hush,
        };
        None
    }

    fn off(&self) -> Option<Step> {
        Some(Step::write([0x0B, self.amplifier | NO_AMPLIFIER]))
    }
}
