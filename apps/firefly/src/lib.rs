// SPDX-License-Identifier: GPL-3.0-only

//! Firefly. It rises while a key is down and sinks while none is, and it has to eat before its light is gone.

#![no_std]
#![forbid(unsafe_code)]

mod game;

use oxiflipper_arcade::{ACROSS, Arcade, Field, Game, OURS};
use oxiflipper_design::{Drawing, Key, drawing};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Random, Scene, Step};

use game::{LIGHT, PIECE, PLACE};

pub type App = Arcade<game::Firefly>;

const LARGE: Drawing = drawing!(
    "...##......"
    "..#..##...."
    "..#....#..."
    "...##..#.#."
    ".########.#"
    "#.#.######."
    "#.#.######."
    ".########.#"
    ".........#."
);
const SMALL: Drawing = drawing!(
    ".##.."
    "..##."
    "#####"
    "####."
);

impl Game for game::Firefly {
    const ABOUT: About = About {
        id: "firefly",
        name: Both { english: "Firefly", portuguese: "Vaga-lume" },
        purpose: Both {
            english: "Fly through a cave before the light is gone",
            portuguese: "Voe pela caverna antes que a luz acabe",
        },
        group: Group::Games,
        folder: "firefly",
        old_folder: None,
        origin: OURS,
    };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: FLIGHT },
        Scene { name: "paused", card: BEST, steps: &[PLAY, PLAY, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[PLAY, PLAY, Step::Wait(6_000)] },
    ];
    const BEST: &'static [Kind<()>] = &[Kind { name: "Oxiflipper Firefly Best", versions: 1..=1, kind: () }];
    const HOW: Both<&'static str> = Both {
        english: "Hold OK to rise. Eat to keep your light",
        portuguese: "Segure OK para subir. Coma para ter luz",
    };
    const COUNTS: Both<&'static str> = Both { english: "Eaten", portuguese: "Comidos" };
    const PICTURE: &'static Drawing = &LARGE;

    fn new(random: &mut Random) -> Self {
        Self::new(random)
    }

    fn score(&self) -> u16 {
        self.score
    }

    fn press(&mut self, _key: Key) {
        self.is_rising = true;
    }

    fn release(&mut self, _key: Key) {
        self.is_rising = false;
    }

    fn let_go(&mut self) {
        self.is_rising = false;
    }

    fn step(&mut self, random: &mut Random) -> bool {
        self.step(random)
    }

    fn draw(&self, field: &mut Field<'_, '_>) {
        for (at, piece) in (0..).zip(&self.pieces) {
            let along = at * PIECE - self.gone;
            field.block(along, 0, PIECE, piece.from);
            field.block(along, piece.to, PIECE, ACROSS - piece.to);
            if let Some(mote) = piece.mote {
                field.block(along, mote - 1, 1, 3);
                field.block(along - 1, mote, 3, 1);
            }
        }
        let height = self.height();
        field.draw(&SMALL, PLACE - 2, height - 2);
        // The light is a tail that gets shorter.
        let tail = i32::from(self.light) * 14 / i32::from(LIGHT);
        for at in (0..=tail).step_by(2) {
            field.dot(PLACE - 4 - at, height);
        }
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Firefly Best\nVersion: 1\nBest: 31\n")]);
const PLAY: Step = Step::Press(Key::Ok);
const UP: Step = Step::Hold(Key::Ok);
const FLIGHT: &[Step] = &[PLAY, PLAY, UP, PLAY];
