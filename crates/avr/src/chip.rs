// SPDX-License-Identifier: GPL-3.0-only

use core::slice;

use crate::CHIPS;

/// A model of AVR.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chip {
    pub name: &'static str,
    pub signature: Signature,
    /// Where the chip counts the first byte of its flash. It is 0 in all but the ATA57, ATA58, ATA82 and ATA85.
    pub flash_start: u32,
    /// In bytes. It is 0 when nobody says how much there is.
    pub flash: u32,
    /// How many bytes of the flash are written at once. None is for old chips, which take one byte after the other.
    pub page: Option<u16>,
    /// In bytes.
    pub eeprom: u16,
    pub(crate) fuses: u8,
    pub(crate) has_lock: bool,
}

/// The three bytes with which a chip says what it is. Models that differ only in the print on them share one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signature(pub [u8; 3]);

/// The two memories that a program and its data are in. An address in either counts bytes from its start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Memory {
    /// It has to be erased, with everything else in the chip, before it is written.
    Flash,
    /// Each byte is erased as it is written.
    Eeprom,
}

/// Bytes that say how a chip works, and what it does not let others do.
///
/// A wrong one can keep the chip from being programmed ever again over these pins: when it takes the clock from a crystal
/// that is not there, or RESET for something else.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Fuse {
    Low,
    High,
    Extended,
    /// The lock bits. Erasing the chip is the only thing that opens them again.
    Lock,
}

/// What is in the fuses of a chip, or what should be.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Fuses([Option<u8>; 4]);

/// Every model with this signature.
pub fn find(signature: Signature) -> impl Iterator<Item = &'static Chip> + Clone {
    CHIPS.iter().filter(move |chip| chip.signature == signature)
}

impl Signature {
    /// The first byte of every AVR.
    pub const ATMEL: u8 = 0x1E;
    /// What some chips say when their lock bits hide what they are. Erasing helps.
    pub const LOCKED: Self = Self([0x00, 0x01, 0x02]);
}

impl Chip {
    pub const fn has(&self, fuse: Fuse) -> bool {
        match fuse {
            Fuse::Low => self.fuses > 0,
            Fuse::High => self.fuses > 1,
            Fuse::Extended => self.fuses > 2,
            Fuse::Lock => self.has_lock,
        }
    }

    pub const fn size(&self, memory: Memory) -> u32 {
        match memory {
            Memory::Flash => self.flash,
            Memory::Eeprom => self.eeprom as u32,
        }
    }

    /// Whether the address of a word in the flash does not fit in the two bytes that an instruction has for it.
    pub(crate) const fn has_segments(&self) -> bool {
        self.flash / 2 > 1 << 16
    }
}

impl Fuse {
    /// In the order in which they are read and written. What is locked can only be erased, so that comes last.
    pub const ALL: [Self; 4] = [Self::Low, Self::High, Self::Extended, Self::Lock];

    /// The name of its field in a `.avr` file.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Low => "Lfuse",
            Self::High => "Hfuse",
            Self::Extended => "Efuse",
            Self::Lock => "Lock",
        }
    }
}

impl Fuses {
    pub(crate) const NONE: Self = Self([None; 4]);

    /// The value of one as a list of bytes, which is how a file has it.
    pub(crate) fn value(&self, fuse: Fuse) -> Option<&[u8]> {
        self.0[fuse as usize].as_ref().map(slice::from_ref)
    }

    pub const fn get(&self, fuse: Fuse) -> Option<u8> {
        self.0[fuse as usize]
    }

    pub const fn set(&mut self, fuse: Fuse, value: u8) {
        self.0[fuse as usize] = Some(value);
    }

    pub(crate) const fn clear(&mut self, fuse: Fuse) {
        self.0[fuse as usize] = None;
    }

    /// Those that are known.
    pub fn iter(&self) -> impl Iterator<Item = (Fuse, u8)> {
        Fuse::ALL.into_iter().filter_map(|fuse| Some((fuse, self.get(fuse)?)))
    }
}
