// SPDX-License-Identifier: GPL-3.0-only AND MIT

use oxiflipper_arcade::{Game, Went};
use oxiflipper_design::Key;
use oxiflipper_kit::Random;

use super::{BARRIER, Invaders, Shape, TALL, WIDE};

const MOMENTUM: Shape = Shape {
    height: 128,
    first: (10, 10),
    edges: (0, 124),
    barrier: (7, 25),
    ship_last: 124,
    muzzle: 0,
    mouth: (5, 10),
    ..WIDE
};

/// As the recording has it. Which shot is in which place of the list is not a rule.
fn look(game: &Invaders) -> String {
    let yaps = game.yaps().fold(0, |bits, (yap, _)| bits | 1 << yap);
    let barriers = game.barriers().fold(0, |bits, (barrier, _)| bits | 1 << barrier);
    let mut look = format!("{} {yaps:x} {barriers:x} {}", game.ship, game.score);
    if let Some((_, (x, y))) = game.yaps().next() {
        look += &format!(" {x},{y}");
    }
    let shots = game.shots.into_iter().flatten().map(|(x, y)| format!("^{x},{y}"));
    let bolts = game.bolts.into_iter().flatten().map(|(x, y)| format!("v{x},{y}"));
    sorted(&shots.chain(bolts).fold(look, |look, shot| look + " " + &shot))
}

fn sorted(look: &str) -> String {
    let (mut shots, rest): (Vec<_>, Vec<_>) =
        look.split_whitespace().partition(|word| word.starts_with('^') || word.starts_with('v'));
    shots.sort_unstable();
    [rest, shots].concat().join(" ")
}

#[test]
fn a_wave_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/yapinvaders").cases() {
        let mut chance = case.get("chance").split(' ').map(|number| number.parse::<u32>().expect("a number"));
        let mut looks = case.get("looks").split_terminator(';').map(str::trim);
        let mut game = Invaders::new(MOMENTUM);
        game.ship = 64;
        let mut went = Went::On;
        for key in case.get("moves").chars() {
            assert_ne!(went, Went::Over, "{}", case.name());
            if key == 'o' {
                game.press(Key::Ok, &mut Random::new(0));
                continue;
            }
            let way = i32::from(key == '>') - i32::from(key == '<');
            went = game.step(way, |count| chance.next().expect("more of the recording") % count);
            if went == Went::Over {
                // Who lost has no yaps there, and what else is in the last look is not seen by anybody.
                let last = looks.next().expect("more of the recording");
                assert_eq!(last.split(' ').next(), Some(game.ship.to_string().as_str()), "{}", case.name());
                assert_eq!(last.split(' ').nth(3), Some(game.score.to_string().as_str()), "{}", case.name());
            } else if game.steps.is_multiple_of(16) {
                assert_eq!(
                    look(&game),
                    sorted(looks.next().expect("more of the recording")),
                    "{} after step {}",
                    case.name(),
                    game.steps
                );
            }
        }
        assert_eq!(went == Went::Over, case.get("end") == "over", "{}", case.name());
        assert_eq!(looks.next(), None, "{}", case.name());
    }
}

/// Our formations are not the one that Momentum's games were recorded in.
#[test]
fn all_that_is_in_the_game_stays_on_the_display() {
    for (shape, width) in [(WIDE, 128), (TALL, 64)] {
        let mut random = Random::new(7);
        let mut game = Invaders::new(shape);
        // It has an end, because the yaps get to the ship.
        while game.step(random.below(3) as i32 - 1, |count| random.below(count)) != Went::Over {
            for (_, (x, y)) in game.yaps() {
                assert!(x >= 2 && x + 7 <= width && y + 4 <= shape.height, "a yap at {x},{y}");
            }
            for (_, (x, _)) in game.barriers() {
                assert!(x + BARRIER.0 >= 0 && x + BARRIER.1 <= width, "a barrier at {x}");
            }
            assert!(game.ship >= 0 && game.ship + 10 <= width);
            // Never hit from above, so that it is the yaps that end it.
            game.bolts = [None; 10];
        }
    }
}
