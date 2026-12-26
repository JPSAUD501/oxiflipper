// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{open, unquote};
use oxiflipper_kit::Pitch;
use oxiflipper_tones::{key_named, name_of_key};

#[test]
fn a_note_has_the_frequency_that_momentum_gives_it() {
    for case in open("toolbox/notes").cases() {
        for note in case.all("note") {
            let (hundredths, name) = note.split_once(' ').expect("two values");
            let name = String::from_utf8(unquote(name)).expect("a text");
            let ours = key_named(&name).map_or(Pitch(0), Pitch::key);
            match name.as_str() {
                // The octave below the first one of Momentum.
                "C-1" => assert_eq!(ours, Pitch(818)),
                "C9" => assert_eq!(ours, Pitch(837_202)),
                "C#4" => assert_eq!(ours, Pitch::key(61)),
                // Momentum does not look at what comes after the octave.
                "C4x" => assert_eq!(ours, Pitch(0)),
                // Both round, and not always to the same hundredth.
                _ => assert!(ours.0.abs_diff(hundredths.parse().expect("a number")) <= 1, "{name}: {ours:?}"),
            }
        }
    }
}

#[test]
fn every_name_leads_back_to_its_key() {
    for key in 0..128 {
        assert_eq!(key_named(name_of_key(key).as_str()), Some(key));
    }
    assert_eq!(["", "G#9", "C99999999999", "C2147483647", "C-", "é4", "Bs4", "C 4"].map(key_named), [None; 8]);
}
