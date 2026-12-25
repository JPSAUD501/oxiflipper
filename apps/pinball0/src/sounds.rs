// SPDX-License-Identifier: GPL-3.0-only

//! What each thing that happens sounds like. The kit has no speaker yet. Once it has one, the app gives it the notes of
//! what [`Game::turn`](crate::game::Game::turn) says, when the person has the sound on.

use crate::game::Event;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    /// The number of the key in MIDI, where 60 is the C in the middle. None is a rest.
    pub key: Option<u8>,
    pub milliseconds: u16,
}

const fn note(key: u8, milliseconds: u16) -> Note {
    Note { key: Some(key), milliseconds }
}

const fn rest(milliseconds: u16) -> Note {
    Note { key: None, milliseconds }
}

const fn each<const COUNT: usize>(keys: [u8; COUNT], milliseconds: u16) -> [Note; COUNT] {
    let mut notes = [rest(milliseconds); COUNT];
    let mut at = 0;
    while at < COUNT {
        notes[at].key = Some(keys[at]);
        at += 1;
    }
    notes
}

/// For a table that cannot be played.
pub const WRONG: &[Note] = &[note(84, 50), rest(50), note(72, 250)];

/// The melodies are those of Momentum's app, but for the short one of a letter, which there is silent.
pub const fn notes(event: Event) -> &'static [Note] {
    match event {
        Event::Flipper => const { &each([60, 61], 10) },
        Event::Rail => const { &each([62, 74], 10) },
        Event::Rollover => const { &each([67, 79], 10) },
        Event::Bumper => const { &each([65, 77], 10) },
        Event::Portal => const { &each([60, 64, 71, 72, 64, 67, 72, 76], 50) },
        Event::BallLost => const { &each([72, 60, 71, 59, 70, 58, 69, 57, 68, 56, 67, 67], 50) },
        Event::Over => {
            const {
                &[
                    rest(500),
                    note(83, 250),
                    note(89, 250),
                    rest(50),
                    note(89, 150),
                    note(89, 150),
                    note(88, 150),
                    note(86, 150),
                    note(84, 1000),
                ]
            }
        }
        // These are felt.
        Event::Released | Event::Pushed | Event::Tilted => &[],
    }
}
