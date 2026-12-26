// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;

use super::*;

/// Their sines end in another digit now and then, and a game is up to 1500 ticks long.
#[track_caller]
fn assert_same(ours: &[f32], case: &Case, theirs: &str) {
    let numbers: Vec<f32, 8> = theirs.split(' ').map(|number| number.parse().expect("a number")).collect();
    let is_same =
        ours.len() == numbers.len() && ours.iter().zip(&numbers).all(|(one, other)| (one - other).abs() < 0.02);
    assert!(is_same, "{}: {ours:?} is not {theirs}", case.name());
}

/// Each tick has the keys that were down, and in the end all that flies has to be the same.
#[test]
fn a_game_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/asteroids").cases() {
        let mut random = Random::new(case.get("seed").parse().expect("a number"));
        let mut game = Game::new(false);
        for keys in case.get("keys").chars() {
            let keys = keys.to_digit(32).expect("a digit");
            let hands = Hands {
                left: keys & 1 != 0,
                right: keys & 2 != 0,
                pushes: keys & 4 != 0,
                brakes: keys & 8 != 0,
                fires: keys & 16 != 0,
            };
            game.tick(hands, false, &mut random);
        }
        let ours = format!("{} {} {}", game.spare, game.score, u8::from(game.is_over));
        assert_eq!(ours, ["lives", "score", "over"].map(|field| case.get(field)).join(" "), "{}", case.name());

        let Ship { body, angle } = &game.ship;
        assert_same(&[body.x, body.y, body.vx, body.vy, *angle], case, case.get("ship"));
        assert_eq!(game.rocks.len(), case.all("rock").count(), "{}", case.name());
        for (Rock { body, angle, size, shape, .. }, theirs) in game.rocks.iter().zip(case.all("rock")) {
            assert_same(&[body.x, body.y, body.vx, body.vy, *angle, *size, f32::from(*shape)], case, theirs);
        }
        assert_eq!(game.bullets.len(), case.all("bullet").count(), "{}", case.name());
        for (Bullet { body, left, .. }, theirs) in game.bullets.iter().zip(case.all("bullet")) {
            assert_same(&[body.x, body.y, f32::from(*left)], case, theirs);
        }
        assert_eq!(game.gifts.len(), case.all("gift").count(), "{}", case.name());
        for (Gift { kind, x, y, is_used, left }, theirs) in game.gifts.iter().zip(case.all("gift")) {
            let numbers = [f32::from(*kind as u8), f32::from(u8::from(*is_used)), f32::from(*left), *x, *y];
            assert_same(&numbers, case, theirs);
        }
        assert_eq!(game.drone.is_some(), case.find("drone").is_some(), "{}", case.name());
        if let Some(Drone { body, left, .. }) = &game.drone {
            assert_same(&[body.x, body.y, f32::from(*left)], case, case.get("drone"));
        }
    }
}
