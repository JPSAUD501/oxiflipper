// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_slotmachine::SlotMachine;
use oxiflipper_stage::{Slot, Stage};

const GAME: &str = "Filetype: Oxiflipper Slot Machine\nVersion: 1\nMoney: 12480\nSixths: 2\nBet: 1200\n";

fn stage(slot: Slot) -> Stage<SlotMachine> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

#[test]
fn who_does_not_wait_for_the_reels_gets_the_same() {
    let spin = |key: Option<Key>| {
        let mut stage = stage(Slot::new(Card::In(&[])));
        stage.press(Key::Ok);
        key.into_iter().for_each(|key| stage.press(key));
        stage.wait(4_000);
        stage.draw()
    };
    let waited = spin(None);
    assert!(spin(Some(Key::Ok)) == waited);
    assert!(spin(Some(Key::Back)) == waited);
}

#[test]
fn the_money_is_there_the_next_time() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    for key in [Key::Ok, Key::Ok, Key::Up, Key::Back] {
        stage.press(key);
    }
    let list = stage.draw();
    stage.press(Key::Back);
    assert!(stage.has_left());
    let mut next = self::stage(stage.slot().clone());
    next.press(Key::Back);
    assert!(next.draw() == list);
}

/// Nobody pressed Back before the power went away.
#[test]
fn a_spin_is_on_the_card_as_soon_as_the_reels_stop() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    stage.press(Key::Ok);
    stage.wait(4_000);
    let game = stage.slot().text("game.txt").expect("a game");
    assert!(game.ends_with("Money: 1900\nSixths: 0\nBet: 300\n"), "{game}");
}

#[test]
fn a_game_that_began_with_no_card_goes_on_one_but_not_over_another_game() {
    let play = |card: Card| {
        let mut stage = stage(Slot::new(Card::Out));
        stage.press(Key::Up);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        stage.slot().text("game.txt").map(str::to_owned)
    };
    assert!(play(Card::In(&[])).is_some_and(|game| game.ends_with("Money: 1500\nSixths: 0\nBet: 310\n")));
    assert_eq!(play(Card::In(&[("game.txt", GAME)])).as_deref(), Some(GAME));
}
