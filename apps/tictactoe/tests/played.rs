// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_tictactoe::TicTacToe;

const FILE: &str = "game.txt";

/// X takes the first square next, and wins with it.
const NEARLY: &str = "Filetype: Oxiflipper Tic Tac Toe\nVersion: 1\nBoard: .OX.XOO.X\nTurn: X\nX: 4\nO: 12\n";
const WON: &str = "Filetype: Oxiflipper Tic Tac Toe\nVersion: 1\nBoard: XOX.XOO.X\nTurn: X\nX: 5\nO: 12\n";
const NEXT: &str = "Filetype: Oxiflipper Tic Tac Toe\nVersion: 1\nBoard: .........\nTurn: X\nX: 5\nO: 12\n";

fn stage(file: &'static str) -> Stage<TicTacToe> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, file.as_bytes());
    let mut stage = Stage::new(slot, Language::English, Turn::Landscape);
    stage.tap(Key::Up);
    stage.tap(Key::Left);
    stage
}

#[test]
fn the_end_of_a_round_stays_until_it_was_seen() {
    let mut stage = stage(NEARLY);
    stage.tap(Key::Ok);
    assert_eq!(stage.slot().text(FILE), Some(WON));
    stage.tap(Key::Ok);
    assert_eq!(stage.slot().text(FILE), Some(WON));
    stage.wait(1_000);
    stage.tap(Key::Ok);
    assert_eq!(stage.slot().text(FILE), Some(NEXT));
}

#[test]
fn a_score_that_the_card_did_not_take_is_saved_as_the_app_closes() {
    let mut stage = stage(NEARLY);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    stage.tap(Key::Ok);
    stage.change_slot(|slot| slot.trouble = None);
    assert_eq!(stage.slot().text(FILE), Some(NEARLY));
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().text(FILE), Some(WON));
}
