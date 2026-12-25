// SPDX-License-Identifier: GPL-3.0-only

//! The sums that say whether a message came whole.

use oxiflipper_signal::Crc;

pub const fn crc4(bytes: &[u8], polynomial: u16, start: u16) -> u8 {
    Crc { width: 4, polynomial, start, is_reflected: false, flip: 0 }.of(bytes) as u8
}

pub const fn crc8(bytes: &[u8], polynomial: u16, start: u16) -> u8 {
    Crc { width: 8, polynomial, start, is_reflected: false, flip: 0 }.of(bytes) as u8
}

/// Each bit has a key, and the keys of those that are 1 are combined. From one bit to the next the key moves right, and
/// `step` goes into it when a 1 falls out.
pub fn digest(bytes: &[u8], step: u8, mut key: u8) -> u8 {
    let mut sum = 0;
    for byte in bytes {
        for bit in (0..8).rev() {
            if byte >> bit & 1 != 0 {
                sum ^= key;
            }
            key = (key >> 1) ^ if key & 1 != 0 { step } else { 0 };
        }
    }
    sum
}

/// The same from the last bit to the first one, with a key that moves left.
pub fn digest_backwards(bytes: &[u8], step: u8, mut key: u8) -> u8 {
    let mut sum = 0;
    for byte in bytes.iter().rev() {
        for bit in 0..8 {
            if byte >> bit & 1 != 0 {
                sum ^= key;
            }
            key = (key << 1) ^ if key & 0x80 != 0 { step } else { 0 };
        }
    }
    sum
}

pub fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum.wrapping_add(*byte))
}

/// The sum of the lowest digits of a number, each of 4 bits.
pub fn sum_of_digits(number: u64, count: u32) -> u32 {
    (0..count).map(|digit| (number >> (4 * digit)) as u32 & 0xF).sum()
}

/// Whether an even number of bits is 1.
pub fn is_even(bytes: &[u8]) -> bool {
    bytes.iter().fold(0, |all, byte| all ^ byte).count_ones().is_multiple_of(2)
}
