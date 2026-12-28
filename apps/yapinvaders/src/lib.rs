// SPDX-License-Identifier: GPL-3.0-only AND MIT

//! Yappy Invaders. Little yapping dogs come down in rows and shoot, and a ship under them shoots back.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod game;
mod icon;

use oxiflipper_arcade::{Arcade, Best, Game, Went, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Key, Line, Turn, Weight, drawing, numerals_width};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Language, License, Origin, Random, Scene, Step};

use game::{BARRIER, Invaders, TALL, WIDE};

pub type App = Arcade<Invaders>;

/// A yap with its mouth shut and open, by turns.
const YAP: [Drawing<'static>; 2] = [
    drawing!(
        "##.....##"
        "#########"
        ".#######."
        ".#.###.#."
        ".#######."
        ".###.###."
        "..#####.."
        "..#...#.."
    ),
    drawing!(
        "##.....##"
        "#########"
        ".#######."
        ".#.###.#."
        ".#######."
        ".##...##."
        "..##.##.."
        ".#.....#."
    ),
];
const SHIP: Drawing = drawing!(
    "....##...."
    "....##...."
    "...####..."
    "...#..#..."
    ".########."
    "##########"
    "##########"
    "##..##..##"
);
const PICTURE: Drawing = drawing!(
    "##.....##....##.....##....##.....##"
    "#########....#########....#########"
    ".#######......#######......#######."
    ".#.###.#......#.###.#......#.###.#."
    ".#######......#######......#######."
    ".###.###......##...##......###.###."
    "..#####........##.##........#####.."
    "..#...#.......#.....#.......#...#.."
    "..................................."
    ".................#................."
    "................###................"
    ".................#................."
    "..................................."
    "................##................."
    "...............####................"
    "...............#..#................"
    ".............########.............."
    "............##########............."
    "............##########............."
    "............##..##..##............."
);

struct Words {
    points: &'static str,
    wave: &'static str,
}

const WORDS: Both<Words> =
    Both { english: Words { points: "Points", wave: "Wave" }, portuguese: Words { points: "Pontos", wave: "Onda" } };

/// Steps for each look of a yap.
const YAPS: u32 = 12;

impl Game for Invaders {
    const ABOUT: About = About {
        id: "yapinvaders",
        name: Both { english: "Yappy Invaders", portuguese: "Yappy Invaders" },
        purpose: Both { english: "Shoot down waves of yaps", portuguese: "Derrube ondas de yaps" },
        group: Group::Games,
        folder: "yapinvaders",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/yappy_invaders",
            authors: "dagnazty",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: &[OK, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: LOST },
    ];
    const BEST: Best = Best::Ours(&[Kind { name: "Oxiflipper Yappy Invaders Best", versions: 1..=1, kind: () }]);
    const PACE: u32 = 30;
    const HOW: Both<&'static str> = Both { english: "Arrows move, OK shoots", portuguese: "Setas movem, OK atira" };
    const COUNTS: Both<&'static str> = Both { english: "Points", portuguese: "Pontos" };

    fn new() -> Self {
        Self::new(WIDE)
    }

    fn picture(&self) -> &'static Drawing<'static> {
        &PICTURE
    }

    fn score(&self) -> u32 {
        self.score
    }

    fn turn(&mut self, turn: Turn) {
        self.fit(if turn == Turn::Portrait { TALL } else { WIDE });
    }

    fn press(&mut self, key: Key, _random: &mut Random) {
        if key == Key::Ok {
            self.shoot();
        }
    }

    fn step(&mut self, way: i32, random: &mut Random) -> Went {
        self.step(way, |count| random.below(count))
    }

    fn draw(&self, _best: u32, language: Language, canvas: &mut Canvas<'_>) {
        let words = WORDS.of(language);
        let score = number(self.score);
        let wave = Line::from_format(format_args!("{} {}", words.wave, self.wave));
        let (middle, width) = (canvas.width() / 2, canvas.width());
        if canvas.is_portrait() {
            canvas.write_numerals(score.as_str(), middle - numerals_width(score.as_str()) / 2, 6);
            canvas.write(wave.as_str(), middle, 26, Align::Center, Weight::Regular);
        } else {
            canvas.write(words.points, 0, 0, Align::Left, Weight::Regular);
            canvas.write(score.as_str(), Weight::Regular.width(words.points) + 4, 0, Align::Left, Weight::Bold);
            canvas.write(wave.as_str(), width, 0, Align::Right, Weight::Regular);
        }
        for (at, (x, y)) in self.yaps() {
            let look = self.steps / YAPS + at as u32;
            canvas.draw(if look.is_multiple_of(2) { &YAP[0] } else { &YAP[1] }, x - 2, y - 4);
        }
        for (_, (x, y)) in self.barriers() {
            canvas.fill(Area::new(x + BARRIER.0, y, BARRIER.1 - BARRIER.0, 3), Ink::Dark);
        }
        // A shot of the ship is a cross, and one of a yap is a line.
        for (x, y) in self.shots.into_iter().flatten() {
            canvas.fill(Area::new(x - 1, y, 3, 1), Ink::Dark);
            canvas.fill(Area::new(x, y - 1, 1, 3), Ink::Dark);
        }
        for (x, y) in self.bolts.into_iter().flatten() {
            canvas.fill(Area::new(x + 1, y, 2, 8), Ink::Dark);
        }
        canvas.draw(&SHIP, self.ship, self.shape.ship_y);
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Yappy Invaders Best\nVersion: 1\nBest: 240\n")]);
const OK: Step = Step::Press(Key::Ok);
const RIGHT: Step = Step::Hold(Key::Right);
const GAME: &[Step] = &[OK, OK, RIGHT, RIGHT, Step::Press(Key::Right), OK, OK, Step::Hold(Key::Ok)];
const LOST: &[Step] = &[OK, OK, RIGHT, RIGHT, Step::Press(Key::Right), OK, OK, Step::Wait(90_000)];
