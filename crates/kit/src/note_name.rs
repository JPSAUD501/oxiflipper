// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;

use crate::Pitch;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// What a player calls a key of the piano, by its number in MIDI: 61 is "C#4".
pub fn name_of_key(key: u8) -> Line {
    Line::from_format(format_args!("{}{}", NAMES[usize::from(key % 12)], i32::from(key / 12) - 1))
}

/// The key with such a name, in capitals or not. Momentum writes an `s` for the `#`, and that is taken too. The highest
/// one is "G9", and there is none for a name that is no note, or that says more than that.
pub fn key_named(name: &str) -> Option<u8> {
    let octave = name.trim_start_matches(|letter: char| !letter.is_ascii_digit() && letter != '-');
    let note = name.get(..name.len() - octave.len())?;
    let is_same = |(own, given): (u8, u8)| match own {
        b'#' => matches!(given, b'#' | b's' | b'S'),
        _ => own == given.to_ascii_uppercase(),
    };
    let at = NAMES.iter().position(|own| own.len() == note.len() && own.bytes().zip(note.bytes()).all(is_same))?;
    let octave: i32 = octave.parse().ok()?;
    let key = octave.checked_add(1)?.checked_mul(12)?.checked_add(at as i32)?;
    u8::try_from(key).ok().filter(|key| *key < 128)
}

impl Pitch {
    /// The one that a player calls this, as [`key_named`] reads it: "A4" is 440 Hz.
    pub fn named(name: &str) -> Option<Self> {
        key_named(name).map(Self::key)
    }
}
