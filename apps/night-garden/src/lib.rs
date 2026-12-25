// SPDX-License-Identifier: GPL-3.0-only

//! Night Garden. A lamp sends lights at the moths that come for its three flowers.

#![no_std]
#![forbid(unsafe_code)]

mod game;

use oxiflipper_arcade::{ACROSS, Arcade, Field, Game, OURS, way};
use oxiflipper_design::{Drawing, Key, drawing};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Random, Scene, Step};

use game::{LAMP, MOTH};

pub type App = Arcade<game::Garden>;

const LARGE: Drawing = drawing!(
    "##.........##"
    "#.##.....##.#"
    "#...#.#.#...#"
    ".#...###...#."
    "..##.###.##.."
    ".#..#####..#."
    "#..#.###.#..#"
    "#.#..###..#.#"
    ".#....#....#."
);
const OPEN: Drawing = drawing!(
    ".#...#."
    "###.##."
    ".####.."
    "#######"
    ".####.."
    "###.##."
    ".#...#."
);
const CLOSED: Drawing = drawing!(
    "......."
    ".##...."
    "..###.."
    "#######"
    "..###.."
    ".##...."
    "......."
);
const FLOWER: Drawing = drawing!(
    "...#."
    "..#.#"
    "##.#."
    "..#.#"
    "...#."
);
const BULB: Drawing = drawing!(
    "###...."
    "####..."
    "#...##."
    "#.....#"
    "#.....#"
    "#.....#"
    "#...##."
    "####..."
    "###...."
);

impl Game for game::Garden {
    const ABOUT: About = About {
        id: "night_garden",
        name: Both { english: "Night Garden", portuguese: "Jardim noturno" },
        purpose: Both { english: "Keep the moths from the flowers", portuguese: "Proteja as flores das mariposas" },
        group: Group::Games,
        folder: "night_garden",
        old_folder: None,
        origin: OURS,
    };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: &[PLAY, Step::Wait(3_000), Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: &[PLAY, Step::Wait(30_000)] },
    ];
    const BEST: &'static [Kind<()>] = &[Kind { name: "Oxiflipper Night Garden Best", versions: 1..=1, kind: () }];
    const HOW: Both<&'static str> = Both {
        english: "Arrows move the lamp. OK sends light",
        portuguese: "As setas movem a lâmpada. OK lança luz",
    };
    const COUNTS: Both<&'static str> = Both { english: "Moths", portuguese: "Mariposas" };
    const PICTURE: &'static Drawing = &LARGE;

    fn new(random: &mut Random) -> Self {
        Self::new(random)
    }

    fn score(&self) -> u16 {
        self.score
    }

    fn press(&mut self, key: Key) {
        match way(key) {
            Some(way) => self.moving = way,
            None => self.is_lit = true,
        }
    }

    fn release(&mut self, key: Key) {
        match way(key) {
            Some(way) if way == self.moving => self.moving = 0,
            Some(_) => {}
            None => self.is_lit = false,
        }
    }

    fn let_go(&mut self) {
        (self.moving, self.is_lit) = (0, false);
    }

    fn step(&mut self, random: &mut Random) -> bool {
        self.step(random)
    }

    fn draw(&self, field: &mut Field<'_, '_>) {
        for at in 0..i32::from(self.flowers) {
            field.draw(&FLOWER, 0, ACROSS / 6 - 2 + at * ACROSS / 3);
        }
        field.draw(&BULB, 6, self.lamp - LAMP);
        for (along, across) in self.lights.iter().flatten() {
            field.block(*along, *across, 4, 1);
        }
        for moth in self.moths.iter().flatten() {
            let (along, across) = (moth.along() - MOTH, moth.across() - MOTH);
            field.draw(if moth.is_open() { &OPEN } else { &CLOSED }, along, across);
            if moth.is_large {
                field.block(along - 1, across, 1, 2 * MOTH + 1);
            }
        }
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Night Garden Best\nVersion: 1\nBest: 57\n")]);
const PLAY: Step = Step::Press(Key::Ok);
const GAME: &[Step] = &[PLAY, Step::Wait(3_000), Step::Hold(Key::Up), Step::Hold(Key::Ok), Step::Press(Key::Ok)];
