// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_game15::Game15;
use oxiflipper_kit::{Card, Files as _, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

const IN_ORDER: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0];

/// A best, and a game that Left solves.
fn one_short(best: u8) -> Slot {
    let mut file = [0; 28];
    file[0] = best;
    file[12..].copy_from_slice(&IN_ORDER);
    file[12..].swap(14, 15);
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("game15.save", &file);
    slot
}

fn stage(slot: Slot) -> Stage<Game15> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn kept(stage: &mut Stage<Game15>) -> [u8; 28] {
    let mut file = [0; 28];
    stage.change_slot(|slot| assert_eq!(slot.read("game15.save", 0, &mut file), Ok(28)));
    file
}

#[test]
fn who_still_plays_as_the_last_tile_arrives_does_not_begin_another_game() {
    let mut stage = stage(one_short(9));
    stage.tap(Key::Left);
    for _ in 0..7 {
        stage.tap(Key::Ok);
    }
    // Another game would be on the card by now.
    stage.press(Key::Back);
    assert_eq!(kept(&mut stage)[12..], IN_ORDER);
}

#[test]
fn a_game_is_kept_when_nobody_moves_for_a_while() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    [Key::Up, Key::Left].iter().for_each(|key| stage.tap(*key));
    stage.wait(4_000);
    assert_ne!(kept(&mut stage)[4], 0);
}

#[test]
fn a_game_that_the_card_did_not_take_is_kept_once_it_does() {
    let mut stage = stage(one_short(9));
    stage.change_slot(|slot| slot.trouble = Some(Trouble::NoCard));
    [Key::Down, Key::Back].iter().for_each(|key| stage.press(*key));
    assert!(!stage.has_left(), "it says that the game is lost");

    // And another device has won with fewer moves on that card.
    stage.press(Key::Ok);
    stage.change_slot(|slot| *slot = one_short(5));
    stage.press(Key::Back);
    assert!(stage.has_left());
    let file = kept(&mut stage);
    assert_eq!((file[0], file[4]), (5, 1));
}
