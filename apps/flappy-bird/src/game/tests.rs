// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::{Game, Went};
use oxiflipper_design::Key;
use oxiflipper_kit::Random;

use super::{Bird, Flight};

#[test]
fn a_flight_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/flappy_bird").cases().iter().filter(|case| case.find("moves").is_some()) {
        let numbers =
            |key: &str| case.get(key).split(' ').map(|word| word.parse::<i32>().expect("a number")).collect::<Vec<_>>();
        let bird = [Bird::Flappy, Bird::Yappy, Bird::Ghost][numbers("bird")[0] as usize];
        let mut gaps = numbers("gaps").into_iter();
        let mut heights = numbers("heights").into_iter();
        let (mut flight, mut went) = (Flight::new(bird), Went::On);
        let (mut ticks, mut flaps) = (0, 0);
        for key in case.get("moves").chars() {
            assert_eq!(went, Went::On, "{}", case.name());
            if key == '^' {
                flight.press(if flaps % 2 == 0 { Key::Ok } else { Key::Up }, &mut Random::new(0));
                flaps += 1;
                continue;
            }
            ticks += 1;
            if ticks % 8 == 0 {
                assert_eq!(Some(flight.height), heights.next(), "{} before tick {ticks}", case.name());
            }
            went = flight.step(|_| gaps.next().expect("more of the recording") as u32 - 1);
        }
        assert_eq!(went == Went::Over, case.get("over") == "1", "{}", case.name());
        assert_eq!(Some(flight.height), heights.next(), "{}", case.name());
        assert_eq!(flight.points as i32, numbers("points")[0], "{}", case.name());
        assert_eq!((gaps.next(), heights.next()), (None, None), "{}", case.name());
    }
}
