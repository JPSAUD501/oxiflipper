// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Signal, Turn};
use oxiflipper_heap_defence::HeapDefence;
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn the_end_is_a_failure_with_the_field_still_there() {
    let mut stage = Stage::<HeapDefence>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.press(Key::Ok);
    while stage.said().is_empty() {
        stage.wait(10);
    }
    assert_eq!(stage.said(), [Signal::Failed.pattern()]);
    assert!(stage.app().is_playing());
    stage.wait(2_000);
    assert!(!stage.app().is_playing());
}

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Heap Defence Best\nVersion: 1\nBest: 42\n";
    const ONE: &str = "Filetype: Oxiflipper Heap Defence Best\nVersion: 1\nBest: 1\n";
    for (card, kept) in [(Card::In(&[]), ONE), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        // The last scene has no card, and one row is full in it.
        let scene = HeapDefence::SCENES.last().expect("a scene");
        let mut stage = Stage::<HeapDefence>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
    }
}
