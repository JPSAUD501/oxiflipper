// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{Case, Golden};

use super::*;
use crate::game::{End, Game};

fn golden() -> Golden {
    oxiflipper_golden::open("apps/chess")
}

fn positions(golden: &Golden) -> impl Iterator<Item = (&Case, Board)> {
    let has_board = golden.cases().iter().filter_map(|case| Some((case, case.find("fen")?)));
    has_board.map(|(case, fen)| (case, Board::from_fen(fen).expect("a position")))
}

fn level(number: &str) -> Level {
    match number {
        "1" => Level::One,
        "2" => Level::Two,
        "3" => Level::Three,
        _ => panic!("there is no level {number}"),
    }
}

/// The chance of smallchesslib.
fn chance(seed: &str) -> impl FnMut() -> u8 {
    let mut state: u16 = seed.parse().expect("a number");
    move || {
        state = state.wrapping_mul(13).wrapping_add(7);
        state as u8 ^ (state >> 8) as u8
    }
}

fn chosen(game: &Game, level: Level, random: &mut impl FnMut() -> u8) -> Option<Move> {
    let mut mind = Mind::new(game.board, level);
    loop {
        if let Some(by) = mind.think(|board| game.repeats(board), &mut *random) {
            return by;
        }
    }
}

fn name(board: &Board, by: Move) -> String {
    let square = |at: u8| format!("{}{}", char::from(b'a' + at % 8), at / 8 + 1);
    let queen = if board.is_promotion(by.from, by.to) { "q" } else { "" };
    format!("{}{}{queen}", square(by.from), square(by.to))
}

#[test]
fn a_position_has_the_moves_and_the_worth_that_it_has_in_momentum() {
    for (case, board) in positions(&golden()) {
        let moves: Vec<_> = Moves::new(board).map(|(by, _)| name(&board, by)).collect();
        assert_eq!(moves.join(" "), case.get("moves"), "{}", case.name());
        let position = board.position();
        assert_eq!(format!("{position:?}").to_lowercase(), case.get("is"), "{}", case.name());
        assert_eq!(worth(&board, position).to_string(), case.get("worth"), "{}", case.name());
        let mut saved = String::new();
        board.to_fen(|letter| saved.push(letter));
        assert_eq!(saved, case.get("saved"), "{}", case.name());
    }
}

#[test]
fn each_level_chooses_as_in_momentum() {
    for (case, board) in positions(&golden()) {
        for line in case.all("chooses") {
            let [number, seed, wanted] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let by = chosen(&Game::new(board), level(number), &mut chance(seed));
            assert_eq!(by.map(|by| name(&board, by)).as_deref(), Some(wanted), "{}, {line}", case.name());
        }
    }
}

#[test]
fn a_game_between_two_levels_goes_as_in_momentum() {
    let golden = golden();
    for case in golden.cases().iter().filter(|case| case.find("played").is_some()) {
        let mut game = Game::new(Board::from_fen(case.get("start")).expect("a position"));
        let (white, black) = case.get("levels").split_once(' ').expect("two levels");
        let mut random = chance(case.get("seed"));
        for (at, wanted) in case.get("played").split(' ').enumerate() {
            assert_eq!(game.end(), None, "{}, before {at}", case.name());
            let number = if game.board.turn == Color::White { white } else { black };
            let by = chosen(&game, level(number), &mut random).expect("a move");
            assert_eq!(name(&game.board, by), wanted, "{}, move {at}", case.name());
            game.take(by);
        }
        let end = match game.end() {
            Some(End::Mate { winner: Color::White }) => "white",
            Some(End::Mate { winner: Color::Black }) => "black",
            Some(End::Stalemate) => "stalemate",
            Some(End::Repeated) => "repeated",
            Some(End::Dead) => "dead",
            Some(End::Quiet) | None => "goes on",
        };
        assert_eq!(end, case.get("ends"), "{}", case.name());
    }
}
