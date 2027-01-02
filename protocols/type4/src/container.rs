// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write};

use oxiflipper_files::{Items, write_hex};
use oxiflipper_stays::Stays;

use crate::commands::MOST_AT_ONCE;

/// What the capability container says: where the message is, and how it is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Container {
    /// Of the specification that the card follows, a digit in each half: 20 is 2.0.
    pub version: u8,
    /// The longest answer to a read, and the most data of a write.
    pub most_read: u16,
    pub most_written: u16,
    /// The number of the file with the message.
    pub file: u16,
    /// How long that file is. The first two bytes are the length of the message.
    pub size: u16,
    /// 0 is that everyone may, and FF that nobody may. The others are the maker's own.
    pub reading: u8,
    pub writing: u8,
}

impl Container {
    /// How many bytes one with one message has.
    pub const LENGTH: usize = 15;

    /// What Momentum's emulated tag says, and ours when nothing else is known.
    pub const DEFAULT: Self = Self {
        version: 0x20,
        most_read: MOST_AT_ONCE,
        most_written: MOST_AT_ONCE,
        file: 0xE104,
        size: 2048,
        reading: 0,
        writing: 0,
    };

    /// How a DESFire is formatted. The frames of the first ones have no room for more.
    pub const FORMATTED: Self = Self { most_read: 0x3A, most_written: 0x34, ..Self::DEFAULT };

    /// None is when it does not say where a message is.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (&[_, _, version, read_high, read_low, write_high, write_low], mut rest) = bytes.split_first_chunk()?;
        if !matches!(version >> 4, 1..=3) {
            return None;
        }
        loop {
            let (&[kind, length], value) = rest.split_first_chunk()?;
            if let (4, &[high, low, size_high, size_low, reading, writing, ..]) = (kind, value) {
                return Some(Self {
                    version,
                    most_read: u16::from_be_bytes([read_high, read_low]),
                    most_written: u16::from_be_bytes([write_high, write_low]),
                    file: u16::from_be_bytes([high, low]),
                    size: u16::from_be_bytes([size_high, size_low]),
                    reading,
                    writing,
                });
            }
            rest = match (length, value) {
                (0xFF, &[high, low, ref value @ ..]) => value.get(usize::from(u16::from_be_bytes([high, low]))..)?,
                _ => value.get(usize::from(length)..)?,
            };
        }
    }

    /// The same from an answer, when that many bytes were asked for. What it says about the message can come after something
    /// else, and then the error is how many bytes to ask for.
    pub(crate) fn find(bytes: &[u8], asked: u16) -> Result<Self, Option<u16>> {
        Self::read(bytes).ok_or_else(|| {
            let length = u16::from_be_bytes(*bytes.first_chunk()?).min(MOST_AT_ONCE);
            (length > asked).then_some(length)
        })
    }

    pub fn bytes(&self) -> [u8; Self::LENGTH] {
        let [read_high, read_low] = self.most_read.to_be_bytes();
        let [write_high, write_low] = self.most_written.to_be_bytes();
        let [high, low] = self.file.to_be_bytes();
        let [size_high, size_low] = self.size.to_be_bytes();
        let start = [0, Self::LENGTH as u8, self.version, read_high, read_low, write_high, write_low];
        let mut bytes = [0; Self::LENGTH];
        let all = start.into_iter().chain([4, 6, high, low, size_high, size_low, self.reading, self.writing]);
        bytes.iter_mut().zip(all).for_each(|(place, byte)| *place = byte);
        bytes
    }

    /// How long a message can be.
    pub const fn room(&self) -> u16 {
        self.size.saturating_sub(2)
    }
}

impl Items for Container {
    fn count(&self) -> usize {
        Self::LENGTH
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        write_hex(self.bytes()[at], out)
    }
}
