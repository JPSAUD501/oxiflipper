// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::{Game, Went};
use oxiflipper_design::Key;
use oxiflipper_kit::Random;

use crate::SPEED;

use super::{Arkanoid, BALLS, Ball, PADDLE, Shape, TALL, WIDE};

/// The whole display.
const MOMENTUM: Shape = Shape { width: 128, height: 64, columns: 13, rows: 4, length: 10, depth: 6 };
/// Where its paddle begins.
const START: i32 = 54;

#[test]
fn a_game_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/arkanoid").cases() {
        let mut chance = case.get("chance").chars();
        let mut chance = move || chance.next().expect("more of the recording") == '1';
        let mut looks = case.get("looks").split_terminator(';').map(str::trim).peekable();
        let mut game = Arkanoid::new(MOMENTUM, SPEED);
        let mut paddle = START;
        for (turn, key) in (1..).zip(case.get("moves").chars()) {
            match key {
                'o' => {
                    game.paddle = paddle;
                    game.throw(if chance() { -1 } else { 1 });
                }
                '^' => game.press(Key::Up, &mut Random::new(0)),
                'v' => game.press(Key::Down, &mut Random::new(0)),
                '<' => paddle -= 8,
                '>' => paddle += 8,
                _ => {}
            }
            game.paddle = paddle;
            game.step(0, || if chance() { 1 } else { -1 });
            if game.ball == Ball::Waiting {
                paddle = START;
            }
            if let Some(look) = looks.next_if(|look| look.split(' ').next() == Some(turn.to_string().as_str())) {
                let ball = match game.ball {
                    Ball::Waiting => "-".to_owned(),
                    Ball::Flying { x, y, .. } => format!("{x},{y}"),
                };
                let Arkanoid { balls, level, score, wall, .. } = game;
                assert_eq!(format!("{turn} {ball} {balls} {level} {score} {wall:x}"), look, "{}", case.name());
            }
        }
        assert_eq!(looks.next(), None, "{}", case.name());
        assert_eq!(game.balls == 0, case.get("end") == "over", "{}", case.name());
    }
}

/// In Momentum it leaves the field on the right.
#[test]
fn the_paddle_goes_to_both_ends_of_the_field_and_no_further() {
    for shape in [WIDE, TALL] {
        let mut game = Arkanoid::new(shape, SPEED);
        for (way, end) in [(-1, 0), (1, shape.width - PADDLE)] {
            for _ in 0..shape.width {
                game.step(way, || 1);
            }
            assert_eq!(game.paddle, end);
        }
    }
}

/// Our fields are not the one that Momentum's games were recorded in.
#[test]
fn both_walls_can_be_broken_and_the_ball_stays_in_the_field() {
    for shape in [WIDE, TALL] {
        let mut random = Random::new(7);
        let mut game = Arkanoid::new(shape, 3);
        let mut aim = 5;
        for _ in 0..200_000 {
            game.throw(1);
            if let Ball::Flying { x, y, dy, .. } = game.ball {
                assert!((0..shape.width).contains(&x) && (0..shape.height).contains(&y), "{x},{y}");
                aim = if dy < 0 { random.below(PADDLE as u32) as i32 } else { aim };
                game.paddle = (x - aim).clamp(0, shape.width - PADDLE);
            }
            assert_ne!(game.step(0, || if random.below(2) == 0 { 1 } else { -1 }), Went::Over);
            if game.level == 3 {
                break;
            }
        }
        // Each brick of the first wall, and then each of the second one, which is worth twice as much.
        assert_eq!((game.level, game.score, game.balls), (3, 52 + 2 * 52, BALLS));
    }
}
