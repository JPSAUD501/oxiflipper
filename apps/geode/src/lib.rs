// SPDX-License-Identifier: GPL-3.0-only

//! Geode. A spark goes back and forth between a mirror and a stone, and the stage ends when it gets to the core.

#![no_std]
#![forbid(unsafe_code)]

mod game;

use oxiflipper_arcade::{Arcade, Field, Game, OURS, way};
use oxiflipper_design::{Drawing, Key, drawing};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Random, Scene, Step};

use game::{BREADTH, Cell, EDGE, LENGTH, MIRROR, REACH, START};

pub type App = Arcade<game::Geode>;

const STONE: Drawing = drawing!(
    "....######...."
    "..##......##.."
    ".#...#..#...#."
    "#...##.##....#"
    "#..#..#..##..#"
    "#.##.####.#..#"
    "#..#.####.##.#"
    "#.##.####.#..#"
    "#..#..#..##..#"
    ".#..##.##...#."
    "..##......##.."
    "....######...."
);

impl Game for game::Geode {
    const ABOUT: About = About {
        id: "geode",
        name: Both { english: "Geode", portuguese: "Geodo" },
        purpose: Both { english: "Break a stone open with a spark", portuguese: "Abra uma pedra com uma faísca" },
        group: Group::Games,
        folder: "geode",
        old_folder: None,
        origin: OURS,
    };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "before the spark", card: BEST, steps: &[PLAY] },
        Scene { name: "in the middle of a game", card: BEST, steps: &[PLAY, PLAY, Step::Wait(4_000)] },
        Scene { name: "paused", card: BEST, steps: &[PLAY, PLAY, Step::Wait(3_000), Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: LOST },
    ];
    const BEST: &'static [Kind<()>] = &[Kind { name: "Oxiflipper Geode Best", versions: 1..=1, kind: () }];
    const HOW: Both<&'static str> = Both {
        english: "Arrows aim, OK throws. Break the core",
        portuguese: "Setas miram, OK lança. Quebre o núcleo",
    };
    const COUNTS: Both<&'static str> = Both { english: "Points", portuguese: "Pontos" };
    const PICTURE: &'static Drawing = &STONE;

    fn new(_random: &mut Random) -> Self {
        Self::new()
    }

    fn score(&self) -> u16 {
        self.score
    }

    fn left(&self) -> u8 {
        self.sparks
    }

    fn press(&mut self, key: Key) {
        match way(key) {
            Some(way) => self.moving = way,
            None => self.throw(),
        }
    }

    fn release(&mut self, key: Key) {
        if way(key) == Some(self.moving) {
            self.moving = 0;
        }
    }

    fn let_go(&mut self) {
        self.moving = 0;
    }

    fn step(&mut self, _random: &mut Random) -> bool {
        self.step()
    }

    fn draw(&self, field: &mut Field<'_, '_>) {
        field.block(MIRROR - 3, self.mirror - REACH, 2, 2 * REACH + 1);
        let (along, across) = self.spark();
        field.block(along - 1, across - 1, 3, 3);
        for (column, cells) in (0..).zip(&self.cells) {
            for (row, cell) in (0..).zip(cells) {
                draw_cell(*cell, START + column * LENGTH, EDGE + row * BREADTH, field);
            }
        }
    }
}

/// With a dot between two, so that each can be told apart.
fn draw_cell(cell: Cell, along: i32, across: i32, field: &mut Field<'_, '_>) {
    let (length, breadth) = (LENGTH - 1, BREADTH - 1);
    match cell {
        Cell::Empty => {}
        Cell::Crystal => {
            for at in 0..breadth {
                field.block(along + 1 + at, across + at, 2, 1);
            }
        }
        Cell::Shell => field.block(along, across, length, breadth),
        // The only one that is hollow.
        Cell::Core => {
            field.block(along, across, length, 1);
            field.block(along, across + breadth - 1, length, 1);
            field.block(along, across, 1, breadth);
            field.block(along + length - 1, across, 1, breadth);
        }
        Cell::Cracked => {
            for (at, side) in (0..length).flat_map(|at| (0..breadth).map(move |side| (at, side))) {
                if (at + side) % 2 == 0 {
                    field.dot(along + at, across + side);
                }
            }
        }
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Geode Best\nVersion: 1\nBest: 1240\n")]);
const PLAY: Step = Step::Press(Key::Ok);
/// The mirror goes away from each spark.
const LOST: &[Step] = &[
    PLAY, PLAY, AWAY, AWAY, LONG, PLAY, BACK, BACK, LONG, PLAY, AWAY, AWAY, LONG, PLAY, BACK, BACK, LONG, PLAY, AWAY,
    AWAY, LONG,
];
const AWAY: Step = Step::Hold(Key::Up);
const BACK: Step = Step::Hold(Key::Down);
const LONG: Step = Step::Wait(20_000);
