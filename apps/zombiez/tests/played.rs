// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_zombiez::Zombiez;

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nZombies: 42\n";
    const THREE: &str = "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nZombies: 3\n";
    for (card, kept) in [(Card::In(&[]), THREE), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        // The last scene has no card, and three zombies are shot in it.
        let scene = Zombiez::SCENES.last().expect("a scene");
        let mut stage = Stage::<Zombiez>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
    }
}

/// What stands beside the field for the shots is as at the start again.
#[test]
fn a_held_ok_reloads() {
    let mut stage = Stage::<Zombiez>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    let shots = |stage: &Stage<Zombiez>| {
        let frame = stage.draw();
        (98..128).flat_map(|x| (30..64).map(move |y| (x, y))).filter(|(x, y)| frame.is_dark(*x, *y)).collect::<Vec<_>>()
    };
    stage.press(Key::Ok);
    let full = shots(&stage);
    for _ in 0..12 {
        stage.tap(Key::Ok);
    }
    let none = shots(&stage);
    assert_ne!(none, full);
    stage.tap(Key::Ok);
    assert_eq!(shots(&stage), none);
    stage.hold(Key::Ok, 400);
    assert_eq!(shots(&stage), full);
}

/// The key comes up while the game stands, so nothing says that it did.
#[test]
fn a_key_from_before_a_pause_is_no_longer_down() {
    let mut stage = Stage::<Zombiez>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.press(Key::Ok);
    stage.down(Key::Down);
    stage.wait(200);
    stage.tap(Key::Back);
    stage.up(Key::Down);
    stage.wait(1_000);
    stage.tap(Key::Ok);
    // The person is in the first columns, before the wall.
    let person = |stage: &Stage<Zombiez>| {
        let frame = stage.draw();
        (1..12).flat_map(|x| (1..63).map(move |y| (x, y))).filter(|(x, y)| frame.is_dark(*x, *y)).collect::<Vec<_>>()
    };
    let before = person(&stage);
    stage.wait(500);
    assert_eq!(person(&stage), before);
}
