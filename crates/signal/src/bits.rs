// SPDX-License-Identifier: GPL-3.0-only

//! Fields that do not start or end where a byte does. The first bit is the highest one of the first byte.

/// Up to 64 bits from a place on, as a number. Bits past the end are zero.
pub fn read(bytes: &[u8], from: usize, count: u32) -> u64 {
    (from..).take(count as usize).fold(0, |number, at| {
        let byte = bytes.get(at / 8).copied().unwrap_or(0);
        number << 1 | u64::from(byte >> (7 - at % 8) & 1)
    })
}

/// Puts the lowest bits of a number from a place on, the highest of them first. Bits past the end are lost.
pub fn write(bytes: &mut [u8], from: usize, count: u32, number: u64) {
    for (at, shift) in (from..).zip((0..count).rev()) {
        if let Some(byte) = bytes.get_mut(at / 8) {
            let mask = 0x80 >> (at % 8);
            let is_set = number.checked_shr(shift).is_some_and(|rest| rest & 1 == 1);
            *byte = if is_set { *byte | mask } else { *byte & !mask };
        }
    }
}

/// The lowest bits of a number in the opposite order, for a code that sends the other end first.
pub const fn reversed(number: u64, count: u32) -> u64 {
    match count {
        0 => 0,
        1..64 => number.reverse_bits() >> (64 - count),
        _ => number.reverse_bits(),
    }
}
