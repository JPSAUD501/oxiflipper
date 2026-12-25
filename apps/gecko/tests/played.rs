// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_gecko::App as Gecko;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

fn playing(card: Card) -> Stage<Gecko> {
    let mut stage = Stage::new(Slot::new(card), Language::English, Turn::Landscape);
    stage.tap(Key::Ok);
    stage
}

#[test]
fn a_long_pause_is_like_a_short_one() {
    let after = |pause| {
        let mut stage = playing(Card::In(&[]));
        stage.tap(Key::Back);
        stage.wait(pause);
        stage.tap(Key::Ok);
        assert!(stage.app().game().score() < 5, "it is still the same game");
        stage.draw()
    };
    assert!(after(1_000) == after(20_000));
}

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Gecko Best\nVersion: 1\nBest: 900\n";
    for (card, is_kept) in [(Card::In(&[]), false), (Card::In(&[("best.txt", BETTER)]), true)] {
        let mut stage = playing(Card::Out);
        stage.wait(10_000);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        let saved = stage.slot().text("best.txt").expect("a best");
        assert_eq!(saved == BETTER, is_kept, "{saved}");
    }
}
