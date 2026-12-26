// SPDX-License-Identifier: GPL-3.0-only

//! What is heard. The tunes are ours. Each begins after the tone of the device's own call, and is over before the next
//! round.

use oxiflipper_kit::{Note, Pitch, Sound};

use crate::stage::Kind;

const START: Note = Note::rest(300);

const fn note(key: u8, milliseconds: u16) -> Note {
    Note::new(Pitch::key(key), milliseconds)
}

/// Goes up, to begin.
const FOCUS: &[Note] = &[START, note(67, 110), note(72, 110), note(76, 110), note(79, 330)];
/// Comes down, to let go.
const SHORT_BREAK: &[Note] = &[START, note(79, 220), note(76, 220), note(72, 440)];
/// Skips along, for there is time.
const LONG_BREAK: &[Note] = &[
    START,
    note(72, 160),
    Note::rest(40),
    note(72, 80),
    note(76, 160),
    Note::rest(40),
    note(79, 160),
    Note::rest(40),
    note(76, 80),
    note(79, 160),
    Note::rest(40),
    note(84, 500),
];

/// The two pitches of Momentum's beeps.
const LOW: u8 = 74;
const HIGH: u8 = 83;

/// What a stage begins with.
pub fn play(sound: &mut dyn Sound, kind: Kind) {
    sound.play(match kind {
        Kind::Focus => FOCUS,
        Kind::ShortBreak => SHORT_BREAK,
        Kind::LongBreak => LONG_BREAK,
    });
}

/// In Momentum it is as loud as the other one.
pub fn beep_softly(sound: &mut dyn Sound) {
    sound.play(&[note(LOW, 250).at(30)]);
}

pub fn beep_loudly(sound: &mut dyn Sound) {
    sound.play(&[note(LOW, 250), note(HIGH, 250), note(LOW, 250)]);
}
