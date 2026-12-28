// SPDX-License-Identifier: GPL-3.0-only

//! The numbers of a block, an entry or a note, lowest byte first. One body for each, not inlined: about a hundred places
//! ask, and each would have its own checks.

#[inline(never)]
pub(crate) fn word(from: &[u8], at: usize) -> u32 {
    (0..2).rev().fold(0, |number, n| number << 8 | u32::from(from[at + n]))
}

#[inline(never)]
pub(crate) fn long(from: &[u8], at: usize) -> u32 {
    (0..4).rev().fold(0, |number, n| number << 8 | u32::from(from[at + n]))
}

pub(crate) fn wide(from: &[u8], at: usize) -> u64 {
    u64::from(long(from, at)) | u64::from(long(from, at + 4)) << 32
}

#[inline(never)]
pub(crate) fn put(into: &mut [u8], at: usize, bytes: &[u8]) {
    into[at..at + bytes.len()].copy_from_slice(bytes);
}

/// The lower half of a number.
pub(crate) fn put_word(into: &mut [u8], at: usize, number: u32) {
    put(into, at, &(number as u16).to_le_bytes());
}

#[inline(never)]
pub(crate) fn put_long(into: &mut [u8], at: usize, number: u32) {
    put(into, at, &number.to_le_bytes());
}

pub(crate) fn put_wide(into: &mut [u8], at: usize, number: u64) {
    put_long(into, at, number as u32);
    put_long(into, at + 4, (number >> 32) as u32);
}
