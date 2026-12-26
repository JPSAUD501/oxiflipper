// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use oxiflipper_stage::{Slot, Stage};

use super::*;
use crate::game::Ball;

/// A letter for each step that Momentum's game was played with, and what it had after some of them. A ball that hits
/// two bricks goes on in another way there, so then only the wall is the same.
#[test]
fn the_ball_and_the_wall_go_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/air_arkanoid");
    let number = |text: &str| text.parse::<f32>().expect("a number");
    for case in golden.cases().iter().filter(|case| case.find("keys").is_some()) {
        let after = |kind| {
            let lines = case.all(kind).map(|line| line.split_once(' ').unwrap_or((line, "")));
            lines.map(|(step, rest)| (step.parse().expect("a step"), rest)).collect::<HashMap<usize, _>>()
        };
        let (at, two, lost, won) = (after("at"), after("two"), after("lost"), after("won"));
        let mut game = Game::new(WIDE);
        for (step, key) in (1..).zip(case.all("keys").flat_map(str::chars)) {
            let place = format!("{}, step {step}", case.name());
            if key == '^' {
                game.throw();
            }
            let went = game.step(Steer::By(match key {
                '<' => -1,
                '>' => 1,
                _ => 0,
            }));
            assert_eq!((went == Went::Lost, went == Went::Won), (lost.contains_key(&step), won.contains_key(&step)));
            let Some(line) = at.get(&step).or(two.get(&step)) else { continue };
            let words = line.split(' ').collect::<Vec<_>>();
            assert_eq!(game.wall(), u64::from_str_radix(words[5], 16).expect("a wall"), "{place}");
            let theirs = [0, 1, 2, 3, 4].map(|at| number(words[at]));
            let [x, y, right, down, _] = theirs;
            if let (Ball::Flying { x, y, right, down }, false) = (&game.ball, two.contains_key(&step)) {
                let ours = [*x, *y, *right, *down, game.paddle];
                assert!(
                    ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < 0.001),
                    "{place}: {ours:?}"
                );
            }
            // From here on with the last digits of theirs, which say on which step a ball gets to the edge.
            if let Ball::Flying { .. } = game.ball {
                game.ball = Ball::Flying { x, y, right, down };
            }
        }
    }
}

fn stage(card: Card) -> Stage<AirArkanoid> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

#[test]
fn the_tilt_puts_the_paddle_where_momentum_does_and_an_arrow_takes_it_over() {
    let golden = oxiflipper_golden::open("apps/air_arkanoid");
    let case = golden.cases().iter().find(|case| case.name() == "tilt").expect("the tilt");
    let mut game = Game::new(WIDE);
    let mut taken = None;
    for line in case.all("tilt") {
        let (pitch, x) = line.split_once(' ').expect("two numbers");
        let pitch = (pitch.parse::<f32>().expect("an angle") * 10.0) as i32;
        game.step(steer(0, Some(Tilt::seen(pitch, 0, Turn::Landscape)), &mut taken));
        assert!((game.paddle - x.parse::<f32>().expect("a place")).abs() < 0.1, "{line}");
    }

    let mut lean = |way, right| steer(way, Some(Tilt { right, down: 0 }), &mut taken);
    assert_eq!(lean(-1, 0), Steer::By(-1));
    // A hand that shakes does not take it back.
    assert_eq!(lean(0, NUDGE), Steer::By(0));
    assert!(matches!(lean(0, NUDGE + 10), Steer::To(_)));
}

#[test]
fn a_ball_flies_only_while_somebody_plays() {
    let mut stage = stage(Card::In(&[]));
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.wait(1_000);
    stage.press(Key::Back);
    let steps = stage.app().game.steps;
    stage.wait(1_000);
    assert!(steps > 0);
    assert_eq!(stage.app().game.steps, steps);
}

#[test]
fn a_time_is_kept_only_when_it_is_the_shortest() {
    let mut slot = Slot::new(BEST);
    assert_eq!(save::keep(&mut slot, 500), Ok(402));
    assert_eq!(save::keep(&mut slot, 83), Ok(83));
    assert_eq!(save::best(&mut slot), Ok(Some(83)));
}
