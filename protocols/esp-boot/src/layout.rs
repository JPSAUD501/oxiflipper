// SPDX-License-Identifier: GPL-3.0-only

//! Where the files of a firmware go in the flash of an ESP, and how a board is told which of two firmwares to start.
//!
//! The places are the ones of the partition tables that boards for the Flipper use. A board with a table of its own can have
//! others.

use crate::Chip;

/// A file that a person can choose, in the order in which they are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Bootloader,
    Partitions,
    /// What the firmware remembers, such as its networks.
    Memory,
    /// Which firmware starts: see [`choice`].
    Choice,
    FirmwareA,
    FirmwareB,
    /// A whole picture of the flash, or anything else that starts with it.
    Custom,
}

impl Part {
    pub const ALL: [Self; 7] = [
        Self::Bootloader,
        Self::Partitions,
        Self::Memory,
        Self::Choice,
        Self::FirmwareA,
        Self::FirmwareB,
        Self::Custom,
    ];

    /// Only the bootloader depends on the chip, which [`Job::Connect`](crate::Job::Connect) finds. Momentum's app asks the
    /// person for it, and a wrong answer leaves a board that does not start.
    pub const fn address(self, chip: Chip) -> u32 {
        match self {
            Self::Bootloader => chip.bootloader(),
            Self::Partitions => 0x8000,
            Self::Memory => 0x9000,
            Self::Choice => 0xE000,
            Self::FirmwareA => 0x1_0000,
            Self::FirmwareB => 0x15_0000,
            Self::Custom => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Firmware {
    A,
    B,
}

/// One of the two sectors that say which firmware starts. The bootloader takes the one with the higher count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub address: u32,
    pub bytes: [u8; 32],
}

/// What to write so that a board starts one of its two firmwares. A counts as 1, and B as 2 or as nothing.
pub const fn choice(firmware: Firmware) -> [Entry; 2] {
    const SECOND: u32 = 0xF000;
    let b = match firmware {
        Firmware::A => entry(0, u32::MAX),
        Firmware::B => entry(2, 0x55F6_3774),
    };
    [Entry { address: 0xE000, bytes: entry(1, 0x4743_989A) }, Entry { address: SECOND, bytes: b }]
}

/// The sum is the CRC-32 of the count.
const fn entry(count: u32, sum: u32) -> [u8; 32] {
    let mut bytes = [0xFF; 32];
    let (count, sum) = (count.to_le_bytes(), sum.to_le_bytes());
    let mut at = 0;
    while at < 4 {
        bytes[at] = count[at];
        bytes[28 + at] = sum[at];
        at += 1;
    }
    bytes
}
