// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::mind::{Level, Mind};

fn choose(game: &Game, level: Level) -> u8 {
    let mut mind = Mind::new(game.board, game.turn, level);
    loop {
        if let Some(square) = mind.think() {
            return square;
        }
    }
}

/// The squares that may be taken, those that the computer takes, what they turn over, and who goes on when somebody
/// can do nothing.
#[test]
fn games_go_as_in_momentum() {
    let mut skipped = 0;
    for case in oxiflipper_golden::open("apps/reversi").cases() {
        let mut game = Game::new();
        for step in case.get("moves").split(' ') {
            let name = format!("{}, {step}", case.name());
            if let Some((allowed, square)) = step.strip_prefix('p').and_then(|step| step.split_once(':')) {
                assert!(game.is_persons_turn(), "{name}");
                assert_eq!(format!("{:016x}", game.board.allowed(game.person)), allowed, "{name}");
                game.take(square.parse().expect("a square"));
            } else if step == "c--" {
                // Ours never had the turn.
                assert!(game.is_persons_turn(), "{name}");
            } else {
                assert!(!game.is_persons_turn(), "{name}");
                let square = choose(&game, Level::Easy);
                if step == "c!!" {
                    // Momentum's does not move when it takes each move to be as bad as can be, and when the person
                    // cannot move either, its game never goes on. Ours takes one all the same.
                    assert!(game.board.allowed(game.turn) >> square & 1 == 1, "{name}");
                    skipped += 1;
                    game.turn = game.person;
                } else {
                    assert_eq!(format!("c{square:02}"), step, "{name}");
                    game.take(square);
                }
            }
        }
        assert_eq!(game.board.is_over(), case.get("end") == "over", "{}", case.name());
    }
    assert!(skipped > 0);
}

#[test]
fn the_hard_one_beats_the_easy_one() {
    let mut random = oxiflipper_kit::Random::new(2026);
    let mut won = 0;
    for round in 0..20 {
        let hard = if round % 2 == 0 { Color::White } else { Color::Black };
        let mut game = Game::new();
        for turn in 0.. {
            if game.board.is_over() {
                break;
            }
            // The first ones by chance, so that no two games are the same.
            let square = if turn < 4 {
                let allowed = game.board.allowed(game.turn);
                let skip = random.below(allowed.count_ones()) as usize;
                (0..64).filter(|square| allowed >> square & 1 == 1).nth(skip).expect("a square")
            } else {
                choose(&game, if game.turn == hard { Level::Hard } else { Level::Easy })
            };
            game.take(square);
        }
        won += u32::from(game.board.count(hard) > game.board.count(hard.other()));
    }
    assert!(won >= 17, "it won {won} of 20");
}
