// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_yatzee::Yatzee;

fn stage(slot: Slot) -> Stage<Yatzee> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

#[test]
fn a_turn_goes_on_the_next_time() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    // The first die is kept, so that it goes back to the one that OK is for as the app opens.
    for key in [Key::Ok, Key::Ok, Key::Up] {
        stage.press(key);
    }
    let dice = stage.draw();
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert!(self::stage(stage.slot().clone()).draw() == dice);
}

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Yatzee Best\nVersion: 1\nPoints: 300\n";
    const THIS: &str = "Filetype: Oxiflipper Yatzee Best\nVersion: 1\nPoints: 289\n";
    for (card, kept) in [(Card::In(&[]), THIS), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        // In the last scene the card is pulled out before the last box.
        let scene = Yatzee::SCENES.last().expect("a scene");
        let mut stage = Stage::<Yatzee>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        // From the list to the end, and then out.
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
    }
}
