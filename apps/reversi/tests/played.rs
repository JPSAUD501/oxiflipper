// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{HEIGHT, Key, Turn, WIDTH};
use oxiflipper_kit::{Card, Files, Language, Trouble};
use oxiflipper_reversi::Reversi;
use oxiflipper_stage::{Slot, Stage};

const SAVE: &str = "reversi.save";
const PERSON: u8 = -1_i8 as u8;
const FLIPPER: u8 = 1;
const TURN: usize = 64;

fn stage(slot: Slot) -> Stage<Reversi> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn empty() -> Slot {
    Slot::new(Card::In(&[]))
}

/// A file with these discs and with the person to move, and the cursor on the first square.
fn file(discs: &[(usize, u8)]) -> [u8; 69] {
    let mut file = [0; 69];
    for (square, disc) in discs {
        file[*square] = *disc;
    }
    file[TURN..TURN + 2].copy_from_slice(&[PERSON, PERSON]);
    file
}

fn with(file: &[u8]) -> Slot {
    let mut slot = empty();
    slot.put(SAVE, file);
    slot
}

fn saved(stage: &Stage<Reversi>) -> Vec<u8> {
    let mut file = vec![0; 100];
    let size = stage.slot().clone().read(SAVE, 0, &mut file).expect("a game on the card");
    file.truncate(size);
    file
}

fn is_saved(stage: &Stage<Reversi>) -> bool {
    stage.slot().names().any(|name| name == SAVE)
}

fn discs(stage: &Stage<Reversi>) -> usize {
    saved(stage)[..TURN].iter().filter(|square| **square != 0).count()
}

#[test]
fn the_flipper_answers_and_the_game_is_there_the_next_time() {
    let mut first = stage(empty());
    first.tap(Key::Ok);
    assert_eq!(saved(&first)[TURN], FLIPPER);
    first.wait(5_000);
    assert_eq!(saved(&first)[TURN], PERSON);
    assert_eq!(discs(&first), 6);

    let again = stage(with(&saved(&first)));
    let (before, after) = (first.draw(), again.draw());
    let dots = (0..WIDTH).flat_map(|x| (0..HEIGHT).map(move |y| (x, y)));
    let changed = dots.filter(|(x, y)| before.is_dark(*x, *y) != after.is_dark(*x, *y)).count();
    assert_eq!(changed, 1, "only the mark on the square that it took last is not kept");
}

#[test]
fn a_game_that_was_left_while_the_flipper_thought_goes_on() {
    let mut first = stage(empty());
    first.tap(Key::Ok);
    let mut again = stage(with(&saved(&first)));
    again.wait(5_000);
    assert_eq!(saved(&again)[TURN], PERSON);
}

#[test]
fn nothing_moves_while_the_list_is_open() {
    let mut stage = stage(empty());
    stage.tap(Key::Ok);
    stage.press(Key::Back);
    stage.wait(60_000);
    assert_eq!(saved(&stage)[TURN], FLIPPER);
    stage.press(Key::Ok);
    stage.wait(5_000);
    assert_eq!(saved(&stage)[TURN], PERSON);
}

#[test]
fn the_end_stays_until_it_was_seen() {
    // The person takes the first square, and there is nothing left of the Flipper.
    let mut stage = stage(with(&file(&[(8, FLIPPER), (16, PERSON)])));
    stage.tap(Key::Ok);
    let end = saved(&stage);
    assert_eq!(end[TURN + 4], 1, "it is over");
    stage.tap(Key::Ok);
    assert_eq!(saved(&stage), end);
    stage.wait(1_000);
    stage.press(Key::Ok);
    assert_eq!(discs(&stage), 4);
}

#[test]
fn a_game_that_the_card_did_not_take_is_saved_as_the_app_closes() {
    let mut stage = stage(empty());
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    stage.tap(Key::Ok);
    assert!(!is_saved(&stage));
    stage.change_slot(|slot| slot.trouble = None);
    stage.tap(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(saved(&stage)[TURN], FLIPPER);
}

#[test]
fn a_look_leaves_the_card_as_it_was() {
    for (slot, is_there) in [(empty(), false), (with(b"not a game"), true)] {
        let mut stage = stage(slot);
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(is_saved(&stage), is_there);
    }
}
