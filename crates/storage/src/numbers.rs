// SPDX-License-Identifier: GPL-3.0-only

//! The numbers of a block, an entry or a note, lowest byte first. About a hundred places ask, and with its own checks in
//! each they would take more.

pub(crate) fn word(from: &[u8], at: usize) -> u32 {
    u16::from_le_bytes(some(from, at)).into()
}

pub(crate) fn long(from: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(some(from, at))
}

pub(crate) fn wide(from: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(some(from, at))
}

fn some<const COUNT: usize>(from: &[u8], at: usize) -> [u8; COUNT] {
    let mut bytes = [0; COUNT];
    bytes.copy_from_slice(&from[at..at + COUNT]);
    bytes
}

pub(crate) fn put(into: &mut [u8], at: usize, bytes: &[u8]) {
    into[at..at + bytes.len()].copy_from_slice(bytes);
}

/// The lower half of a number.
pub(crate) fn put_word(into: &mut [u8], at: usize, number: u32) {
    put(into, at, &(number as u16).to_le_bytes());
}

pub(crate) fn put_long(into: &mut [u8], at: usize, number: u32) {
    put(into, at, &number.to_le_bytes());
}

pub(crate) fn put_wide(into: &mut [u8], at: usize, number: u64) {
    put(into, at, &number.to_le_bytes());
}
