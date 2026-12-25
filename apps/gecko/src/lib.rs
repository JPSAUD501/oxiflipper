// SPDX-License-Identifier: GPL-3.0-only

//! Gecko. It runs between two walls, and any key makes it leap to the other one, away from the thorns.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod game;

use oxiflipper_arcade::{Arcade, Field, Game, OURS};
use oxiflipper_design::{Drawing, Key, drawing};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Random, Scene, Step};

use game::{PLACE, THORN, Wall};

pub type App = Arcade<game::Gecko>;

/// Its feet are on the wall at the upper side.
const RUNNING: Drawing = drawing!(
    "..#...#...."
    "..##.##...."
    "#..#######."
    ".##########"
    "...#######."
    "..........."
    "..........."
);
const LEAPING: Drawing = drawing!(
    ".#.......#."
    "..#.....#.."
    "...######.."
    "###########"
    "...######.."
    "..#.....#.."
    ".#.......#."
);

impl Game for game::Gecko {
    const ABOUT: About = About {
        id: "gecko",
        name: Both { english: "Gecko", portuguese: "Lagartixa" },
        purpose: Both { english: "Leap from wall to wall", portuguese: "Salte de parede em parede" },
        group: Group::Games,
        folder: "gecko",
        old_folder: None,
        origin: OURS,
    };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: &[PLAY, PLAY] },
        Scene { name: "paused", card: BEST, steps: &[PLAY, PLAY, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[PLAY, Step::Wait(10_000)] },
    ];
    const BEST: &'static [Kind<()>] = &[Kind { name: "Oxiflipper Gecko Best", versions: 1..=1, kind: () }];
    const HOW: Both<&'static str> =
        Both { english: "Any key leaps to the other wall", portuguese: "Qualquer tecla salta para a outra parede" };
    const COUNTS: Both<&'static str> = Both { english: "Steps", portuguese: "Passos" };
    const PICTURE: &'static Drawing = &LEAPING;

    fn new(random: &mut Random) -> Self {
        Self::new(random)
    }

    fn score(&self) -> u16 {
        self.score()
    }

    fn press(&mut self, _key: Key) {
        self.leap();
    }

    fn step(&mut self, random: &mut Random) -> bool {
        self.step(random)
    }

    fn draw(&self, field: &mut Field<'_, '_>) {
        match (self.is_leaping(), self.wall) {
            (true, _) => field.draw(&LEAPING, PLACE, self.across),
            (false, Wall::Near) => field.draw(&RUNNING, PLACE, self.across),
            (false, Wall::Far) => field.draw_over(&RUNNING, PLACE, self.across),
        }
        for thorns in &self.thorns {
            for at in 0..thorns.length {
                // A tip every four dots.
                let height = THORN - 3 * (at % 4 - 1).abs();
                let across = if thorns.wall == Wall::Near { 0 } else { thorns.across() + THORN - height };
                field.block(thorns.along() + at, across, 1, height);
            }
        }
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Gecko Best\nVersion: 1\nBest: 318\n")]);
const PLAY: Step = Step::Press(Key::Ok);
