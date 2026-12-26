// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_etch::App;
use oxiflipper_kit::{Card, Language, Pitch};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn the_pencil_is_heard_and_felt_as_it_goes_down_and_up() {
    let mut stage = Stage::<App>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.hold(Key::Ok, 600);
    stage.press(Key::Right);
    stage.press(Key::Ok);
    // The notes of Momentum's app.
    let notes = stage.heard().iter().map(|heard| heard.note.pitch).collect::<Vec<_>>();
    assert_eq!(notes, [79, 84, 79, 76].map(Pitch::key));
    assert_eq!(stage.felt(), 2);
}

#[test]
fn a_key_while_it_is_shaken_only_ends_that() {
    let mut stage = Stage::<App>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    for key in [Key::Ok, Key::Back, Key::Up] {
        stage.press(key);
    }
    // Twice in a hurry, on Clear.
    stage.tap(Key::Ok);
    stage.tap(Key::Ok);
    stage.wait(1_000);
    assert!(stage.app().board().grid.is_empty());
    for key in [Key::Back, Key::Down, Key::Down, Key::Ok] {
        stage.press(key);
    }
    assert!(!stage.app().board().grid.is_empty());
}
