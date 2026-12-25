// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The field of Momentum is as long as its display.
const END: i32 = 128;

fn places<const COUNT: usize>(text: &str) -> [Option<Place>; COUNT] {
    let mut places = text.split(';').map(|place| {
        let (along, across) = place.split_once(',')?;
        Some(Place { along: along.parse().expect("a number"), across: across.parse().expect("a number") })
    });
    core::array::from_fn(|_| places.next().expect("a place"))
}

/// Each step begins as it began there, with the same keys and the same zombies, and has to end the same. Where they stood
/// still because no shot was in the air, ours do not.
#[test]
fn a_step_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/zombiez").cases() {
        let mut game = Game::new();
        game.lives = case.get("lives").parse().expect("a number");
        let mut steps = case.all("step");
        for key in case.get("moves").chars() {
            match key {
                '^' => game.shift(-1),
                'v' => game.shift(1),
                '!' => game.shoot(),
                'r' => game.reload(),
                _ => {
                    let step = steps.next().expect("a step");
                    let [lives, points, used, is_over, person, shots, zombies, came] =
                        step.split(' ').collect::<Vec<_>>()[..]
                    else {
                        panic!("{step} is not a step");
                    };
                    let number = |text: &str| text.parse::<u16>().expect("a number");
                    let is_still = game.shots.iter().all(Option::is_none) && !game.wants_shot;
                    let mut came = came.split(';').filter_map(|across| across.parse().ok());
                    game.advance(END, key == ':', || came.next().expect("one more zombie"));
                    let theirs = Game {
                        lives: number(lives),
                        points: number(points),
                        used: number(used).into(),
                        is_over: is_over == "1",
                        person: number(person).into(),
                        shots: places(shots),
                        zombies: places(zombies),
                        ..Game::new()
                    };
                    if !is_still {
                        assert_eq!(all(&game), all(&theirs), "{}: {step}", case.name());
                    }
                    game = theirs;
                }
            }
        }
        assert!(steps.next().is_none(), "{} has more steps", case.name());
    }
}

fn all(game: &Game) -> impl PartialEq + std::fmt::Debug + use<> {
    let Game { person, lives, points, is_over, shots, used, zombies, .. } = *game;
    (person, lives, points, is_over, shots, used, zombies)
}
