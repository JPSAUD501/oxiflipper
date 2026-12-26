// SPDX-License-Identifier: GPL-3.0-only

/// Bits with the highest one first, as nearly all of these cards have them. What is past the end is zero.
pub fn bits(bytes: &[u8], at: usize, count: usize) -> u64 {
    (at..at + count).fold(0, |value, at| {
        let byte = bytes.get(at / 8).copied().unwrap_or_default();
        value << 1 | u64::from(byte >> (7 - at % 8) & 1)
    })
}

/// The two digits of a byte, if they are digits.
pub fn decimal(byte: u8) -> Option<u8> {
    let (tens, ones) = (byte >> 4, byte & 0x0F);
    (tens < 10 && ones < 10).then_some(tens * 10 + ones)
}

/// A whole number at the beginning, with the first byte the highest.
pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..)?.first_chunk().copied().map(u32::from_be_bytes)
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..)?.first_chunk().copied().map(u16::from_be_bytes)
}

/// Looks a code up in a list of ours.
pub fn named<K: PartialEq>(list: &[(K, &'static str)], code: K) -> Option<&'static str> {
    list.iter().find(|(known, _)| *known == code).map(|(_, name)| *name)
}
