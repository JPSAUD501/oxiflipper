// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bomberduck::Bomberduck;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_bomb_does_not_go_off_in_a_pause() {
    let mut stage = Stage::<Bomberduck>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.tap(Key::Ok);
    let before = stage.draw();
    stage.tap(Key::Back);
    stage.wait(60_000);
    stage.tap(Key::Ok);
    assert!(stage.draw() == before);
    stage.wait(1_000);
    assert!(stage.app().is_playing(), "the duck still stands on the bomb");
}

#[test]
fn a_level_that_is_passed_is_where_the_next_game_begins() {
    let saved = |level: &str| format!("Filetype: Oxiflipper Bomberduck Level\nVersion: 1\nLevel: {level}\n");
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("level.txt", saved("6").as_bytes());
    let mut stage = Stage::<Bomberduck>::new(slot, Language::English, Turn::Landscape);
    // The way out of the field that the random numbers of the stage give.
    for key in "UDRBLUDRRDBULLRRDRRBDRRRRBLLRRDDLBRUDLL".chars() {
        stage.press(match key {
            'U' => Key::Up,
            'D' => Key::Down,
            'L' => Key::Left,
            'R' => Key::Right,
            _ => Key::Ok,
        });
    }
    assert_eq!(stage.slot().text("level.txt"), Some(saved("7").as_str()));
}
