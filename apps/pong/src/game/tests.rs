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
