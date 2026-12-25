// SPDX-License-Identifier: GPL-3.0-only

//! What a reader can say to a tag of this family, as NXP's datasheets have it.

pub const VERSION: u8 = 0x60;
pub const READ: u8 = 0x30;
pub const FAST_READ: u8 = 0x3A;
pub const WRITE: u8 = 0xA2;
/// The older form of a write, with the page first and then 16 bytes, of which 4 count.
pub const OLD_WRITE: u8 = 0xA0;
/// All 64 bytes of the fast memory of an NTAG I2C Plus.
pub const FAST_WRITE: [u8; 3] = [0xA6, 0xF0, 0xFF];
pub const SIGNATURE: [u8; 2] = [0x3C, 0x00];
pub const COUNTER: u8 = 0x39;
pub const ADD: u8 = 0xA5;
pub const TEARING: u8 = 0x3E;
pub const PASSWORD: u8 = 0x1B;
pub const KEY: [u8; 2] = [0x1A, 0x00];
pub const SECTOR: [u8; 2] = [0xC2, 0xFF];
pub const VIRTUAL_CARD: u8 = 0x4B;

/// In front of what still has an answer in the login of an Ultralight C.
pub const MORE: u8 = 0xAF;

// Answers of 4 bits.
pub const YES: u8 = 0xA;
pub const NO: u8 = 0x0;
/// The checksum or the parity was wrong.
pub const NOT_UNDERSTOOD: u8 = 0x1;
/// There were too many wrong passwords.
pub const LOCKED: u8 = 0x4;
