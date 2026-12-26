// SPDX-License-Identifier: GPL-3.0-only

//! The sounds of Momentum's app, note by note.

use oxiflipper_kit::{Note, Pitch};

/// A tune at a quarter of the loudness, with a rest where a note is zero. The numbers are keys of the piano.
const fn tune<const COUNT: usize>(keys: [u8; COUNT]) -> [Note; COUNT] {
    let mut notes = [Note::rest(250); COUNT];
    let mut at = 0;
    while at < COUNT {
        if keys[at] > 0 {
            notes[at] = Note::new(Pitch::key(keys[at]), 250).at(25);
        }
        at += 1;
    }
    notes
}

/// Before the first game. Momentum plays it again and again, until the person begins.
pub const WELCOME: [Note; 24] =
    tune([64, 67, 72, 0, 67, 0, 64, 67, 72, 0, 67, 0, 62, 65, 71, 0, 65, 0, 62, 65, 71, 0, 65, 0]);

/// The rules do not have this move.
pub const MISTAKE: [Note; 3] = [Note::new(Pitch::key(60), 10), Note::rest(10), Note::new(Pitch::key(57), 10)];

pub const CHEER: [Note; 4] = [
    Note::new(Pitch::key(60), 100),
    Note::new(Pitch::key(64), 100),
    Note::new(Pitch::key(67), 100),
    Note::new(Pitch::key(69), 100),
];
