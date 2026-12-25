// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Whether it is still there after so many steps on this wall.
fn is_safe(game: &Gecko, random: &Random) -> bool {
    let (mut game, mut random) = (game.clone(), random.clone());
    (0..TIME).all(|_| game.step(&mut random))
}

#[test]
fn who_looks_a_leap_ahead_always_gets_through() {
    for start in 1..200 {
        let mut random = Random::new(start);
        let mut game = Gecko::new(&mut random);
        for step in 0..10_000 {
            if !is_safe(&game, &random) {
                game.leap();
            }
            assert!(game.step(&mut random), "start {start}, step {step}, score {}", game.score());
        }
    }
}
