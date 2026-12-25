// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_color_guess::ColorGuess;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "color_guess.conf";

fn after(card: Card, keys: &[Key]) -> Stage<ColorGuess> {
    let mut stage = Stage::new(Slot::new(card), Language::English, Turn::Landscape);
    keys.iter().for_each(|key| stage.press(*key));
    stage
}

/// Momentum's app writes the same bytes.
#[test]
fn the_settings_are_in_the_file_of_momentum() {
    let stage = after(Card::In(&[]), &[Key::Down, Key::Down, Key::Down, Key::Ok]);
    let kept = "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 0\nLed: 1\nSaveSettings: 1\n";
    assert_eq!(stage.slot().text(FILE), Some(kept));
}

#[test]
fn a_file_that_says_so_is_left_alone() {
    const LEFT: &str = "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 1\nLed: 1\nSaveSettings: 0\n";
    let stage = after(Card::In(&[(FILE, LEFT)]), &[Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(LEFT));
}

#[test]
fn the_time_stands_still_in_a_pause() {
    let mut stage = after(Card::In(&[]), &[Key::Ok]);
    stage.tap(Key::Back);
    stage.wait(60_000);
    let mut other = after(Card::In(&[]), &[Key::Ok]);
    other.tap(Key::Back);
    for stage in [&mut stage, &mut other] {
        // Out to the first list and back into the round.
        [Key::Back, Key::Ok].into_iter().for_each(|key| stage.press(key));
    }
    assert!(stage.draw() == other.draw());
}
