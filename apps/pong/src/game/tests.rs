// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The paddle of the person is put where it was, because the keys of ours move it in another way.
#[test]
fn a_play_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/pong");
    for case in golden.cases() {
        let numbers = |field: &str| -> Vec<i32> {
            let numbers = case.get(field).split([' ', ',']).map(|text| text.parse().expect("a number"));
            numbers.collect()
        };
        let begins = case.get("begins");
        let towards = if begins.contains("left") { Side::Rival } else { Side::Person };
        let mut game = Game::new(Ball::new(towards, begins.contains("down")));
        let (balls, person, rival) = (numbers("ball"), numbers("person"), numbers("rival"));
        let mut paces = numbers("speeds").into_iter();
        for (step, (ball, (person, rival))) in balls.chunks(2).zip(person.into_iter().zip(rival)).enumerate() {
            game.person = person;
            game.advance(|| paces.next().expect("one more pace"));
            assert_eq!(([game.ball.x, game.ball.y], game.rival), ([ball[0], ball[1]], rival), "{} {step}", case.name());
        }
        assert_eq!(format!("{} - {}", game.points.0, game.points.1), case.get("score"), "{}", case.name());
    }
}

/// Momentum's paddle stands still at first, and moves as the key comes up. Ours does neither.
#[test]
fn a_key_moves_the_paddle_for_as_long_as_it_is_down() {
    let mut game = Game::new(Ball::new(Side::Rival, true));
    let steps = |game: &mut Game| {
        [(); 4].map(|()| {
            game.step(|| 1);
            game.person
        })
    };
    game.go(-1);
    assert_eq!(steps(&mut game), [24, 24, 21, 18]);
    // A tap on the other one, and then the first is still down.
    game.go(1);
    game.stop(1);
    assert_eq!(steps(&mut game), [19, 16, 13, 10]);
    game.stop(-1);
    assert_eq!(steps(&mut game), [10; 4]);
}
