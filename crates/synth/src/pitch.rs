// SPDX-License-Identifier: GPL-3.0-only

use crate::{RATE, TURN};

const OCTAVES: u16 = 8;
const HIGHEST: u16 = (12 * OCTAVES - 1) << 8;
/// The notes of the highest octave, C-7 to B-7, in 1024ths of a hertz.
const TOP: [u32; 12] = [
    2_143_232, 2_270_679, 2_405_703, 2_548_756, 2_700_308, 2_860_882, 3_030_999, 3_211_223, 3_402_178, 3_604_480,
    3_818_813, 4_045_895,
];

fn semitone(number: u16) -> u32 {
    TOP[usize::from(number % 12)] >> (OCTAVES - 1 - number / 12)
}

/// How far a wave goes in a sample, for a note in 256ths of a semitone.
pub fn step(note: u16) -> u32 {
    let note = note.min(HIGHEST);
    let (number, part) = (note >> 8, u32::from(note & 0xff));
    let mut frequency = semitone(number);
    if part > 0 {
        // There is a next one: the highest note has no part.
        frequency += (semitone(number + 1) - frequency) * part / 256;
    }
    // A quarter of both sides, so that the highest note fits.
    frequency * (TURN / 1024 / 4) / (RATE / 4)
}
