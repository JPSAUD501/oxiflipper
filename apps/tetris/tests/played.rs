// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Frame, Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_tetris::Tetris;

fn stage() -> Stage<Tetris> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

/// The row right over the line under the field.
fn is_something_on_the_floor(frame: &Frame) -> bool {
    (49..79).any(|x| frame.is_dark(x, 60))
}

#[test]
fn a_held_down_makes_the_piece_faster() {
    let mut stage = stage();
    stage.wait(1_500);
    assert!(!is_something_on_the_floor(&stage.draw()));
    stage.hold(Key::Down, 1_500);
    assert!(is_something_on_the_floor(&stage.draw()));
}

#[test]
fn ok_turns_the_piece_as_it_goes_down_and_again_while_it_stays_there() {
    let (mut held, mut left_alone) = (stage(), stage());
    held.down(Key::Ok);
    let mut turns = 0;
    for at in 0..200 {
        let before = if at == 0 { (stage().draw(), left_alone.draw()) } else { (held.draw(), left_alone.draw()) };
        held.wait(10);
        left_alone.wait(10);
        // What both do is only a row down.
        let has_turned = held.draw() != before.0 && left_alone.draw() == before.1;
        assert!(at > 0 || has_turned, "the finger is still on the key");
        turns += u32::from(has_turned);
    }
    assert!(turns > 1);
}

#[test]
fn nothing_falls_while_it_is_paused() {
    let mut stage = stage();
    let before = stage.draw();
    stage.tap(Key::Back);
    stage.wait(60_000);
    stage.tap(Key::Ok);
    assert!(stage.draw() == before);
}

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Tetris Best\nVersion: 1\nLines: 42\n";
    const ONE: &str = "Filetype: Oxiflipper Tetris Best\nVersion: 1\nLines: 1\n";
    for (card, kept) in [(Card::In(&[]), ONE), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        // The last scene has no card, and one row goes away in it.
        let scene = Tetris::SCENES.last().expect("a scene");
        let mut stage = Stage::<Tetris>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
    }
}
