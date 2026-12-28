// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_roots_of_life::RootsOfLife;
use oxiflipper_stage::{Slot, Stage};

fn open(slot: Slot, turn: Turn) -> Stage<RootsOfLife> {
    Stage::new(slot, Language::English, turn)
}

#[test]
fn a_game_that_is_not_over_is_there_the_next_time() {
    for turn in [Turn::Landscape, Turn::Portrait] {
        let mut stage = open(Slot::new(Card::In(&[])), turn);
        for key in [Key::Up, Key::Ok, Key::Left, Key::Up, Key::Ok, Key::Right] {
            stage.press(key);
        }
        let before = stage.draw();
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert!(open(stage.slot().clone(), turn).draw() == before);
    }
}

#[test]
fn a_game_that_is_over_is_not() {
    let scene = RootsOfLife::SCENES.last().expect("a scene");
    let mut stage = Stage::<RootsOfLife>::play(scene, Language::English, Turn::Landscape);
    // From the list to the end, and then out.
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().names().collect::<Vec<_>>(), ["best.txt"]);
}

#[test]
fn a_saved_game_that_cannot_be_is_a_new_one() {
    const GOOD: &str = include_str!("game.txt");
    let new = open(Slot::new(Card::In(&[])), Turn::Landscape).draw();
    let with = |text: &str| {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("game.txt", text.as_bytes());
        open(slot, Turn::Landscape).draw()
    };
    assert!(with(GOOD) != new);
    let nothing = format!("Shape:{}", " 00".repeat(49));
    let line = |key: &str| GOOD.lines().find(|line| line.starts_with(key)).expect("a line");
    for (key, bad) in [
        ("Size", "Size: 200 200"),
        ("Water", "Water: 42 0"),
        ("Piece", "Piece: 41 0 3 3"),
        ("Piece", "Piece: 0 0 8 1"),
        ("Shape", "Shape: 00"),
        ("Shape", nothing.as_str()),
        ("Row", ""),
    ] {
        assert!(with(&GOOD.replacen(line(key), bad, 1)) == new, "{bad}");
    }
}
