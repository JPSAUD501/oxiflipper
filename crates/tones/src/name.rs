// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;

/// What a player calls a key of the piano, by its number in MIDI: 61 is "C#4".
pub fn name_of_key(key: u8) -> Line {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    Line::from_format(format_args!("{}{}", NAMES[usize::from(key % 12)], i32::from(key / 12) - 1))
}
