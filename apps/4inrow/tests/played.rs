// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_4inrow::FourInARow;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

fn stage(slot: Slot) -> Stage<FourInARow> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn tap(stage: &mut Stage<FourInARow>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.tap(*key));
}

/// Both stay in their own column, and X was first.
fn let_x_win(stage: &mut Stage<FourInARow>) {
    for _ in 0..3 {
        tap(stage, &[Key::Ok, Key::Right, Key::Ok, Key::Left]);
    }
    stage.tap(Key::Ok);
}

fn leave(stage: &mut Stage<FourInARow>) {
    tap(stage, &[Key::Back, Key::Back]);
    assert!(stage.has_left());
}

fn kept(x: u16, o: u16, columns: &str) -> String {
    format!("Filetype: Oxiflipper 4 in a Row\nVersion: 1\nX: {x}\nO: {o}\nColumns: {columns}\n")
}

#[test]
fn the_score_and_a_game_that_is_not_over_are_there_the_next_time() {
    let mut first = stage(Slot::new(Card::In(&[])));
    let_x_win(&mut first);
    first.wait(1_000);
    tap(&mut first, &[Key::Ok, Key::Ok, Key::Left, Key::Ok]);
    leave(&mut first);
    assert_eq!(first.slot().text("game.txt"), Some(kept(1, 0, "43").as_str()));

    let mut second = stage(first.slot().clone());
    second.tap(Key::Ok);
    leave(&mut second);
    assert_eq!(second.slot().text("game.txt"), Some(kept(1, 0, "434").as_str()));
}

#[test]
fn who_still_plays_as_the_game_ends_does_not_begin_another_one() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    let_x_win(&mut stage);
    let end = stage.draw();
    stage.tap(Key::Ok);
    assert!(stage.draw() == end);
}

#[test]
fn what_was_won_with_no_card_goes_on_top_of_what_the_card_has() {
    let mut stage = stage(Slot::new(Card::Out));
    let_x_win(&mut stage);
    stage.change_slot(|slot| {
        *slot = Slot::new(Card::In(&[]));
        slot.put("game.txt", kept(3, 12, "").as_bytes());
    });
    leave(&mut stage);
    assert_eq!(stage.slot().text("game.txt"), Some(kept(4, 12, "").as_str()));
}
