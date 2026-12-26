// SPDX-License-Identifier: GPL-3.0-only

use crate::bits;

/// Leaves out one bit in every so many, such as the parity after each eight, and puts the others in a row at the start
/// of `to`. Says how many they are. The first that is left out is the last of the first group.
pub fn without_every(every: usize, bytes: &[u8], from: usize, count: usize, to: &mut [u8]) -> usize {
    let kept = (0..count).filter(|at| !(at + 1).is_multiple_of(every));
    kept.enumerate().map(|(to_bit, at)| bits::write(to, to_bit, 1, bits::read(bytes, from + at, 1))).count()
}
