// SPDX-License-Identifier: GPL-3.0-only

//! What each thing that happens sounds like, and the color of the light with it.

use oxiflipper_kit::{Note, Pitch, Rgb};

use crate::game::Event;

/// Keys of the piano, each as long as the others.
const fn each<const COUNT: usize>(keys: [u8; COUNT], milliseconds: u16) -> [Note; COUNT] {
    let mut notes = [Note::rest(milliseconds); COUNT];
    let mut at = 0;
    while at < COUNT {
        notes[at] = Note::new(Pitch::key(keys[at]), milliseconds);
        at += 1;
    }
    notes
}

/// For a table that cannot be played.
pub const WRONG: &[Note] = &[Note::new(Pitch::key(84), 50), Note::rest(50), Note::new(Pitch::key(72), 250)];

/// A color, and for how many milliseconds. It is the color of Momentum's app, which mixes two of them for a portal and
/// for a ball that is lost. A tilt has a light of its own.
pub const fn light(event: Event) -> Option<(Rgb, u16)> {
    match event {
        Event::Bumper => Some((Rgb::BLUE, 100)),
        Event::Portal => Some((Rgb::new(255, 0, 255), 400)),
        Event::Pushed => Some((Rgb::RED, 100)),
        Event::BallLost => Some((Rgb::new(255, 255, 0), 600)),
        Event::Flipper | Event::Rail | Event::Rollover | Event::Released | Event::Tilted | Event::Over => None,
    }
}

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
                    Note::rest(500),
                    Note::new(Pitch::key(83), 250),
                    Note::new(Pitch::key(89), 250),
                    Note::rest(50),
                    Note::new(Pitch::key(89), 150),
                    Note::new(Pitch::key(89), 150),
                    Note::new(Pitch::key(88), 150),
                    Note::new(Pitch::key(86), 150),
                    Note::new(Pitch::key(84), 1000),
                ]
            }
        }
        // These are felt.
        Event::Released | Event::Pushed | Event::Tilted => &[],
    }
}
