// SPDX-License-Identifier: GPL-3.0-only

//! T-Rex Runner. A dinosaur runs, OK or Up lets it jump, and it gets faster with each cactus that it leaves behind.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod game;
mod icon;

use oxiflipper_arcade::{Arcade, Best, Game, Went, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Key, Line, Weight, numerals_width};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Language, License, Origin, Random, Scene, Step};

use art::{CACTUS, JUMPS, RUNS};
use game::{PLACE, Run, TALL};

pub type App = Arcade<Run>;

const BEST_WORD: Both<&'static str> = Both { english: "Best", portuguese: "Recorde" };

/// Steps for each leg.
const LEG: u32 = 4;
/// How much of the road is in sight.
const ROAD: i32 = 128;
/// What lies on the ground, from the left and down, in dots. It comes again after as much road.
const STONES: [(i32, i32, i32); 9] =
    [(3, 3, 2), (17, 5, 3), (31, 2, 1), (44, 4, 2), (58, 6, 1), (71, 3, 3), (86, 5, 1), (101, 2, 2), (115, 5, 3)];

impl Game for Run {
    const ABOUT: About = About {
        id: "t_rex_runner",
        name: Both { english: "T-Rex Runner", portuguese: "T-Rex Runner" },
        purpose: Both { english: "Run and jump over the cactuses", portuguese: "Corra e pule os cactos" },
        group: Group::Games,
        folder: "t_rex_runner",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/t_rex_runner",
            authors: "Rrycbarm",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "with a best", card: BEST, steps: &[] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "in the air", card: BEST, steps: JUMP },
        Scene { name: "paused", card: BEST, steps: &[OK, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: LOST },
    ];
    const BEST: Best = Best::Ours(&[Kind { name: "Oxiflipper T-Rex Runner Best", versions: 1..=1, kind: () }]);
    const PACE: u32 = 50;
    const HOW: Both<&'static str> =
        Both { english: "OK jumps. Avoid the cactuses", portuguese: "OK pula. Não toque nos cactos" };
    const COUNTS: Both<&'static str> = Both { english: "Cactuses", portuguese: "Cactos" };

    fn new() -> Self {
        Self::default()
    }

    fn picture(&self) -> &'static Drawing<'static> {
        &RUNS[0]
    }

    fn score(&self) -> u32 {
        self.passed
    }

    fn press(&mut self, key: Key, _random: &mut Random) {
        if matches!(key, Key::Ok | Key::Up) {
            self.jump();
        }
    }

    fn step(&mut self, _way: i32, random: &mut Random) -> Went {
        self.step(|count| random.below(count))
    }

    fn draw(&self, best: u32, language: Language, canvas: &mut Canvas<'_>) {
        let (score, width) = (number(self.passed), canvas.width());
        let best = Line::from_format(format_args!("{} {}", BEST_WORD.of(language), best.max(self.passed)));
        if canvas.is_portrait() {
            let middle = width / 2;
            canvas.write_numerals(score.as_str(), middle - numerals_width(score.as_str()) / 2, 4);
            canvas.write(best.as_str(), middle, 23, Align::Center, Weight::Regular);
            self.draw_bend(canvas);
            self.draw_road(Way::Back, UPPER, canvas);
            self.draw_road(Way::Here, LOWER, canvas);
            self.draw_dinosaur(LOWER, canvas);
        } else {
            canvas.write(best.as_str(), 2, 2, Align::Left, Weight::Regular);
            canvas.write(score.as_str(), width - 2, 1, Align::Right, Weight::Bold);
            canvas.fill(Area::new(0, WIDE, width, 1), Ink::Dark);
            self.draw_road(Way::Here, WIDE, canvas);
            self.draw_dinosaur(WIDE, canvas);
        }
    }
}

/// Where the ground is. In portrait the display is only wide enough for half of the road, so the other half is over it:
/// it comes down a hill, round a bend at the right edge. A person sees as far ahead as in landscape, and as large, and
/// there is as much room for a jump.
const WIDE: i32 = 56;
const UPPER: i32 = 58;
const LOWER: i32 = 119;

/// Which way the road goes by.
#[derive(Clone, Copy)]
enum Way {
    /// To the left, up to the dinosaur.
    Here,
    /// To the right, up to the bend.
    Back,
}

impl Run {
    /// What is on the road, with the ground at this height.
    fn draw_road(&self, way: Way, ground: i32, canvas: &mut Canvas<'_>) {
        // From a place on the road to the display, for something of this length.
        let on_display = |x: i32, length: i32| match way {
            Way::Here => x,
            Way::Back => ROAD - x - length,
        };
        let ran = (self.ran % ROAD as u32) as i32;
        for (x, y, length) in STONES {
            // One that leaves at the near end comes in again at the far one.
            for x in [x - ran, x - ran + ROAD] {
                canvas.fill(Area::new(on_display(x, length), ground + y, length, 1), Ink::Dark);
            }
        }
        if let Some(cactus) = self.cactus {
            canvas.draw(&CACTUS, on_display(cactus, CACTUS.width()), ground - CACTUS.height());
        }
    }

    /// Both grounds, and the edge of the hill between them.
    fn draw_bend(&self, canvas: &mut Canvas<'_>) {
        const ROUND: i32 = 3;
        let edge = canvas.width() - 1;
        for ground in [UPPER, LOWER] {
            canvas.fill(Area::new(0, ground, edge - ROUND + 1, 1), Ink::Dark);
        }
        for at in 1..ROUND {
            canvas.dot(edge - ROUND + at, UPPER + at, Ink::Dark);
            canvas.dot(edge - ROUND + at, LOWER - at, Ink::Dark);
        }
        canvas.fill(Area::new(edge, UPPER + ROUND, 1, LOWER - UPPER - 2 * ROUND + 1), Ink::Dark);
    }

    fn draw_dinosaur(&self, ground: i32, canvas: &mut Canvas<'_>) {
        let dinosaur = match self.steps / LEG % 2 {
            _ if self.is_in_the_air() => &JUMPS,
            0 => &RUNS[0],
            _ => &RUNS[1],
        };
        canvas.draw(dinosaur, PLACE, ground - TALL - self.height());
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper T-Rex Runner Best\nVersion: 1\nBest: 24\n")]);
const OK: Step = Step::Press(Key::Ok);
/// The jump that ends the first one is over a cactus, and so is the one that ends the second.
const JUMP: &[Step] = &[OK, OK, Step::Wait(4_000), OK];
const GAME: &[Step] = &[OK, OK, Step::Wait(4_000), OK, Step::Wait(3_000), OK, Step::Wait(3_000)];
const LOST: &[Step] = &[OK, OK, Step::Wait(4_000), OK, Step::Wait(3_000), OK, Step::Wait(60_000)];
