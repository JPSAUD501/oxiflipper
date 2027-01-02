// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use oxiflipper_stays::Stays;

use oxiflipper_files::{Error, Fault, Part, Value};

use crate::file::collect;

/// How the radio listens and sends: the modulation, how wide it hears and how loud it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Preset {
    /// On and off, heard 270 kHz wide.
    Am270,
    /// On and off, heard 650 kHz wide.
    Am650,
    /// Two frequencies that are 2.38 kHz away from the middle.
    Fm238,
    /// Two frequencies that are 47.6 kHz away from the middle.
    Fm476,
    /// Whatever a file says.
    Custom(Registers),
}

/// What the registers of the radio chip, a CC1101, are set to.
///
/// It is kept as upstream has it in files: a register and its value, one pair after the other, then two zeros, then the
/// eight bytes of the power table.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub struct Registers {
    bytes: [u8; Registers::LONGEST],
    length: u8,
}

const AM270: Registers = Registers::literal(&[
    0x02, 0x0D, 0x03, 0x47, 0x08, 0x32, 0x0B, 0x06, 0x14, 0x00, 0x13, 0x00, 0x12, 0x30, 0x11, 0x32, 0x10, 0x67, 0x18,
    0x18, 0x19, 0x18, 0x1D, 0x40, 0x1C, 0x00, 0x1B, 0x03, 0x20, 0xFB, 0x22, 0x11, 0x21, 0xB6, 0x00, 0x00, 0x00, 0xC0,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
]);
const AM650: Registers = Registers::literal(&[
    0x02, 0x0D, 0x03, 0x07, 0x08, 0x32, 0x0B, 0x06, 0x14, 0x00, 0x13, 0x00, 0x12, 0x30, 0x11, 0x32, 0x10, 0x17, 0x18,
    0x18, 0x19, 0x18, 0x1D, 0x91, 0x1C, 0x00, 0x1B, 0x07, 0x20, 0xFB, 0x22, 0x11, 0x21, 0xB6, 0x00, 0x00, 0x00, 0xC0,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
]);
const FM238: Registers = fm(0x04);
const FM476: Registers = fm(0x47);
pub(crate) const FM95: Registers = fm(0x24);
pub(crate) const FM15K: Registers = Registers::literal(&[
    0x02, 0x0D, 0x03, 0x47, 0x08, 0x32, 0x0B, 0x06, 0x15, 0x32, 0x14, 0x00, 0x13, 0x00, 0x12, 0x00, 0x11, 0x32, 0x10,
    0xA7, 0x18, 0x18, 0x19, 0x1D, 0x1D, 0x92, 0x1C, 0x00, 0x1B, 0x04, 0x20, 0xFB, 0x22, 0x17, 0x21, 0xB6, 0x00, 0x00,
    0x00, 0x12, 0x0E, 0x34, 0x60, 0xC5, 0xC1, 0xC0,
]);
pub(crate) const PAGERS: Registers = Registers::literal(&[
    0x02, 0x0D, 0x07, 0x04, 0x08, 0x32, 0x0B, 0x06, 0x10, 0x64, 0x11, 0x93, 0x12, 0x0C, 0x13, 0x02, 0x14, 0x00, 0x15,
    0x15, 0x18, 0x18, 0x19, 0x16, 0x1B, 0x07, 0x1C, 0x00, 0x1D, 0x91, 0x20, 0xFB, 0x21, 0x56, 0x22, 0x10, 0x00, 0x00,
    0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
]);

const MSK_99K: Registers = Registers::literal(&[
    0x02, 0x06, 0x03, 0x07, 0x04, 0x46, 0x05, 0x4C, 0x09, 0x00, 0x06, 0x00, 0x0A, 0x00, 0x08, 0x05, 0x0C, 0x23, 0x0B,
    0x06, 0x14, 0xF8, 0x13, 0x22, 0x12, 0x72, 0x11, 0xF8, 0x10, 0x5B, 0x15, 0x47, 0x18, 0x18, 0x19, 0x16, 0x1D, 0xB2,
    0x1C, 0x00, 0x1B, 0xC7, 0x22, 0x10, 0x21, 0x56, 0x1A, 0x1C, 0x29, 0x59, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00,
]);
const GFSK_9K99: Registers = Registers::literal(&[
    0x02, 0x06, 0x03, 0x47, 0x08, 0x05, 0x0B, 0x06, 0x04, 0x46, 0x05, 0x4C, 0x09, 0x00, 0x06, 0x00, 0x10, 0xC8, 0x11,
    0x93, 0x12, 0x12, 0x15, 0x34, 0x18, 0x18, 0x19, 0x16, 0x1B, 0x43, 0x1C, 0x40, 0x1D, 0x91, 0x20, 0xFB, 0x00, 0x00,
    0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
]);

/// Those that only differ in how far the two frequencies are apart, which is register 0x15.
const fn fm(deviation: u8) -> Registers {
    Registers::literal(&[
        0x02, 0x0D, 0x0B, 0x06, 0x08, 0x32, 0x07, 0x04, 0x14, 0x00, 0x13, 0x02, 0x12, 0x04, 0x11, 0x83, 0x10, 0x67,
        0x15, deviation, 0x18, 0x18, 0x19, 0x16, 0x1D, 0x91, 0x1C, 0x00, 0x1B, 0x07, 0x20, 0xFB, 0x22, 0x10, 0x21,
        0x56, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ])
}

/// The name that a file has for whatever is not one of the others.
const CUSTOM: &str = "FuriHalSubGhzPresetCustom";
/// The field of a file that has them.
pub(crate) const REGISTERS: &str = "Custom_preset_data";

/// What the name of a preset alone says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Named {
    Am270,
    Am650,
    Fm238,
    Fm476,
    Custom,
}

impl Named {
    pub fn of(name: &str) -> Option<Self> {
        let all = [Self::Am270, Self::Am650, Self::Fm238, Self::Fm476, Self::Custom];
        all.into_iter().find(|named| named.name() == name)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Am270 => "FuriHalSubGhzPresetOok270Async",
            Self::Am650 => "FuriHalSubGhzPresetOok650Async",
            Self::Fm238 => "FuriHalSubGhzPreset2FSKDev238Async",
            Self::Fm476 => "FuriHalSubGhzPreset2FSKDev476Async",
            Self::Custom => CUSTOM,
        }
    }

    /// The preset, which has these when it is none of the others.
    pub const fn with(self, registers: &Registers) -> Preset {
        match self {
            Self::Am270 => Preset::Am270,
            Self::Am650 => Preset::Am650,
            Self::Fm238 => Preset::Fm238,
            Self::Fm476 => Preset::Fm476,
            Self::Custom => Preset::Custom(*registers),
        }
    }
}

impl Preset {
    /// For packets, at 99.97 kBaud, with a phase that turns by a quarter for each bit. The registers of this one and the
    /// next are those of Momentum (`lib/subghz/devices/cc1101_configs.c`), so the two firmwares hear each other.
    pub const MSK_99K: Self = Self::Custom(MSK_99K);
    /// For packets, at 9.99 kBaud, on two frequencies that are 19 kHz away from the middle. The chat of Momentum speaks
    /// like this. It reaches farther than the other.
    pub const GFSK_9K99: Self = Self::Custom(GFSK_9K99);

    /// The name in a file.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Am270 => Named::Am270,
            Self::Am650 => Named::Am650,
            Self::Fm238 => Named::Fm238,
            Self::Fm476 => Named::Fm476,
            Self::Custom(_) => Named::Custom,
        }
        .name()
    }

    /// None for the custom one, which has no meaning without its registers.
    pub fn named(name: &str) -> Option<Self> {
        let named = Named::of(name).filter(|named| *named != Named::Custom)?;
        Some(named.with(&Registers::NONE))
    }

    pub const fn registers(&self) -> &Registers {
        match self {
            Self::Am270 => &AM270,
            Self::Am650 => &AM650,
            Self::Fm238 => &FM238,
            Self::Fm476 => &FM476,
            Self::Custom(registers) => registers,
        }
    }

    /// Whether the chip builds and checks packets with it. With all others the signal goes through as it is, high or low,
    /// and what is for one of the two is nothing for the other.
    pub fn is_for_packets(&self) -> bool {
        // PKTCTRL0. Two of its bits say where the data comes from. After a reset it is packets.
        let format = self.registers().pairs().filter(|(register, _)| *register == 0x08).last();
        format.is_none_or(|(_, value)| value & 0x30 == 0)
    }
}

impl Registers {
    /// All 47 registers, the two zeros and the power table.
    pub const LONGEST: usize = 47 * 2 + 2 + 8;
    /// TEST0. The addresses after it are orders to the chip, and one of them makes it transmit (datasheet of the CC1101).
    const LAST: u8 = 0x2E;

    /// Before any of them came.
    pub(crate) const NONE: Self = Self::literal(&[]);

    const fn literal(bytes: &[u8]) -> Self {
        let mut all = [0; Self::LONGEST];
        all.split_at_mut(bytes.len()).0.copy_from_slice(bytes);
        Self { bytes: all, length: bytes.len() as u8 }
    }

    pub fn new(bytes: &[u8]) -> Result<Self, Fault> {
        if bytes.len() > Self::LONGEST {
            return Err(Fault::TooMany);
        }
        let registers = Self::literal(bytes);
        registers.check().map(|()| registers)
    }

    /// Takes the bytes that this part of a line has, behind those of the parts before it. Only [`check`](Self::check)
    /// says whether all of them make sense.
    pub(crate) fn collect(&mut self, part: &Part<'_>, value: Value<'_>) -> Result<(), Error> {
        self.length = collect(part, value, &mut self.bytes, self.length.into())? as u8;
        Ok(())
    }

    pub(crate) fn check(&self) -> Result<(), Fault> {
        let (length, end) = (self.bytes().len(), self.pairs().count() * 2);
        if length == 0 {
            Err(Fault::Missing(REGISTERS))
        } else if length < end + 2 + 8 || !length.is_multiple_of(2) {
            Err(Fault::TooFew)
        } else if self.pairs().any(|(address, _)| address > Self::LAST) {
            Err(Fault::OutOfRange)
        } else {
            Ok(())
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length.into()]
    }

    /// Each register to set, and its value.
    pub fn pairs(&self) -> impl Iterator<Item = (u8, u8)> {
        let pairs = self.bytes().as_chunks().0.iter().map(|[register, value]| (*register, *value));
        // Register 0 is a pin that is not used, so upstream took it for the end.
        pairs.take_while(|(register, _)| *register != 0)
    }

    /// The power table.
    pub fn power(&self) -> [u8; 8] {
        let from = self.pairs().count() * 2 + 2;
        self.bytes[from..].first_chunk().copied().unwrap_or_default()
    }
}

impl fmt::Debug for Registers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.bytes().fmt(f)
    }
}
