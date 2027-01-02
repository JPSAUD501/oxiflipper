// SPDX-License-Identifier: GPL-3.0-only

//! The numbers of a block, an entry or a note, lowest byte first. Where the place is known when this is compiled, each is
//! one instruction, so they are always inlined.

#[inline(always)]
pub(crate) fn word<const N: usize>(from: &[u8; N], at: usize) -> u32 {
    u32::from(from[at]) | u32::from(from[at + 1]) << 8
}

#[inline(always)]
pub(crate) fn long<const N: usize>(from: &[u8; N], at: usize) -> u32 {
    u32::from_le_bytes([from[at], from[at + 1], from[at + 2], from[at + 3]])
}

#[inline(always)]
pub(crate) fn wide<const N: usize>(from: &[u8; N], at: usize) -> u64 {
    u64::from(long(from, at)) | u64::from(long(from, at + 4)) << 32
}

#[inline(always)]
pub(crate) fn put_word<const N: usize>(into: &mut [u8; N], at: usize, number: u32) {
    [into[at], into[at + 1]] = (number as u16).to_le_bytes();
}

#[inline(always)]
pub(crate) fn put_long<const N: usize>(into: &mut [u8; N], at: usize, number: u32) {
    [into[at], into[at + 1], into[at + 2], into[at + 3]] = number.to_le_bytes();
}

#[inline(always)]
pub(crate) fn put_wide<const N: usize>(into: &mut [u8; N], at: usize, number: u64) {
    put_long(into, at, number as u32);
    put_long(into, at + 4, (number >> 32) as u32);
}
