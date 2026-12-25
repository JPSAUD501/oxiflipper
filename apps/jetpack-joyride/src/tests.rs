// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_kit::Files;
use oxiflipper_stage::{Slot, Stage};

use super::*;

fn stage(card: Card) -> Stage<JetpackJoyride> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

fn on_card(stage: &Stage<JetpackJoyride>) -> Save {
    Save::read(&mut stage.slot().clone()).expect("a card")
}

const BEFORE: Save = Save { best: 0x2b78, coins: 7 };

#[test]
fn the_flyer_waits_for_ok_and_goes_up_only_while_it_is_down() {
    let mut stage = stage(SCORES);
    stage.wait(10_000);
    assert_eq!(stage.app().world.distance, 0);
    stage.down(Key::Ok);
    stage.wait(400);
    let high = stage.app().world.y;
    assert!(high < 32 - 10);
    stage.up(Key::Ok);
    stage.wait(2_000);
    assert_eq!(stage.app().world.y, 49);
}

#[test]
fn a_game_that_is_left_in_the_middle_counts() {
    let mut stage = stage(SCORES);
    stage.hold(Key::Ok, 500);
    stage.wait(5_000);
    // Nothing is written while it goes on.
    assert_eq!(on_card(&stage), BEFORE);
    stage.press(Key::Back);
    let game = stage.app().game();
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(on_card(&stage), BEFORE.and(game));
}

#[test]
fn what_the_card_did_not_take_is_added_to_the_one_that_comes_next() {
    let mut stage = stage(Card::Out);
    let mut games = Save::default();
    for _ in 0..2 {
        stage.hold(Key::Ok, 500);
        while !matches!(stage.app().state, State::Over { .. }) {
            stage.wait(1_000);
        }
        assert_eq!(stage.app().trouble, Some(Trouble::NoCard));
        games = games.and(stage.app().game());
        // A new one.
        stage.press(Key::Ok);
    }
    assert!(games.coins > stage.app().game().coins);
    stage.change_slot(|slot| *slot = Slot::new(SCORES));
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(on_card(&stage), BEFORE.and(games));
}

#[test]
fn only_a_held_ok_clears_the_scores() {
    let mut stage = stage(SCORES);
    stage.hold(Key::Ok, 500);
    stage.press(Key::Back);
    stage.press(Key::Up);
    stage.press(Key::Ok);
    assert_eq!(on_card(&stage), BEFORE);
    stage.hold(Key::Ok, 1_000);
    assert_eq!(on_card(&stage), Save::default());
    let mut bytes = [1; 9];
    assert_eq!(stage.slot().clone().read("jetpack.save", 0, &mut bytes), Ok(8));
}

#[test]
fn clearing_can_be_tried_again_when_the_card_is_back() {
    let mut stage = stage(SCORES);
    stage.hold(Key::Ok, 500);
    stage.press(Key::Back);
    stage.press(Key::Up);
    stage.change_slot(|slot| *slot = Slot::new(Card::Out));
    stage.hold(Key::Ok, 1_000);
    stage.change_slot(|slot| *slot = Slot::new(SCORES));
    stage.hold(Key::Ok, 1_000);
    assert_eq!(on_card(&stage), Save::default());
}
