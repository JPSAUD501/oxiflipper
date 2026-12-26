// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the firmware, for when nothing plays from the card. It is made of pieces that move, in few steps and with
//! rests between them, because each new picture costs battery. The theme of ours has the same body: see `tools/dolphin`.

mod parts;

use oxiflipper_design::{Area, Canvas, Drawing, Ink, LINE, drawing};
use oxiflipper_packs::Tail;

use crate::{balloon, balloon_size};
use parts::{BODY, FINS, GLAD, LEAPS, LOOKS_DOWN, LOOKS_UP, OPEN, SHUT, TAILS, TIRED};

/// A piece of it, by how far its corner is from the middle of the body.
struct Part {
    x: i32,
    y: i32,
    drawing: Drawing<'static>,
}

impl Part {
    const fn new(x: i32, y: i32, drawing: Drawing<'static>) -> Self {
        Self { x, y, drawing }
    }

    fn draw(&self, canvas: &mut Canvas<'_>, (x, y): (i32, i32), ink: Ink) {
        self.drawing.dots().for_each(|(column, row)| canvas.dot(x + self.x + column, y + self.y + row, ink));
    }
}

/// What it does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ours {
    /// It lies in the water, moves its tail for a while, and blows.
    Rests,
    Sleeps,
    Glad,
    /// Once, out of the water and in again. Then it comes up, with sparks over it.
    Leaps,
    /// The place of a card swims there, without one.
    NoCard,
    BadCard,
    WornBattery,
    /// The folder is open, and nothing is in it.
    NoFiles,
}

/// How long a step takes, in milliseconds.
const STEP: u32 = 250;
/// The same for what goes through the air.
const SHORT: u32 = 80;
/// How many short steps it is in the air, and how many it takes to come up after that.
const FLIES: i32 = 18;
const COMES_UP: i32 = 5;

/// The tail and how far the body is over its place, while it swims on the spot.
const SWIMS: [(usize, i32); 8] = [(1, 0), (2, 0), (2, 1), (1, 1), (1, 1), (0, 1), (0, 0), (1, 0)];

/// How the dolphin is in one step.
#[derive(Clone, Copy)]
struct Pose {
    tail: usize,
    fin: usize,
    eye: &'static Part,
    /// How far it is over its place, or under it.
    up: i32,
}

const STILL: Pose = Pose { tail: 1, fin: 0, eye: &OPEN, up: 0 };

/// The surface is this far under the middle of its body.
const FLOATS: i32 = 9;
/// From the middle to its tail, to its beak and to the top of its fin.
const BEHIND: i32 = 38;
const AHEAD: i32 = 20;
const OVER: i32 = 15;

impl Ours {
    /// `time` is in milliseconds, and goes on for as long as it does this. What it says goes beside it, or over it when the
    /// display is upright.
    pub fn draw(self, canvas: &mut Canvas<'_>, time: u32, words: Option<&str>) {
        let (width, height) = (canvas.width(), canvas.height());
        let said = words.map(|words| (words, balloon_size(words)));
        let has_thing = self.thing(0).is_some();
        let (x, surface) = match (canvas.is_portrait(), said) {
            (false, None) => ((width - AHEAD + BEHIND) / 2, height - 14),
            (false, Some(_)) => (BEHIND + 1, height - 12),
            // What it says, the dolphin, and what is under water.
            (true, said) => {
                let over = OVER + FLOATS + said.map_or(0, |(_, (_, tall))| tall + 8);
                let under = if has_thing { 34 } else { 12 };
                ((width - AHEAD + BEHIND) / 2, LINE + (height - LINE - over - under) / 2 + over)
            }
        };
        let step = (time / STEP) as i32;
        if self == Self::Leaps {
            leap(canvas, (x, surface), (time / SHORT) as i32);
        } else {
            self.pose(step).draw(canvas, (x, surface - FLOATS));
            if self == Self::Sleeps {
                snore(canvas, (x + AHEAD, surface - FLOATS - 12), step / 4 % 8);
            } else if self == Self::Rests {
                blow(canvas, (x + 4, surface - FLOATS - 13), step % REST - BLOWS);
            }
        }
        if let (false, Some(thing)) = (canvas.is_portrait(), self.thing(step)) {
            let place = x + AHEAD + (width - x - AHEAD - thing.width()) / 2;
            put(canvas, thing, place, surface - thing.height() + 3 - step / 4 % 2);
        }
        water(canvas, surface, self.waves(step, time));
        if let (true, Some(thing)) = (canvas.is_portrait(), self.thing(step)) {
            put(canvas, thing, (width - thing.width()) / 2, surface + 12 - step / 4 % 2);
        }
        let Some((words, (wide, tall))) = said else { return };
        if canvas.is_portrait() {
            let top = surface - FLOATS - OVER - 8 - tall;
            balloon(canvas, (width - wide) / 2, top, words, Some(Tail::CenterBottom));
        } else {
            let room = Area::new(x + AHEAD + 4, LINE + 2, width - x - AHEAD - 4, 0);
            balloon(canvas, room.x + (room.width - wide).max(0) / 2, room.y, words, Some(Tail::LeftBottom));
        }
    }

    fn pose(self, step: i32) -> Pose {
        let swims = |step: i32| {
            let (tail, up) = SWIMS[step.rem_euclid(8) as usize];
            Pose { tail, up, ..STILL }
        };
        let blinks = |pose: Pose, is_now: bool| if is_now { Pose { eye: &SHUT, ..pose } } else { pose };
        match self {
            Self::Rests => {
                let at = step % REST;
                let pose = if at < 16 { swims(at) } else { STILL };
                let eye = if (BLOWS..BLOWS + 6).contains(&at) { &LOOKS_UP } else { &OPEN };
                blinks(Pose { eye, ..pose }, at == 22 || at == 40)
            }
            // It goes down as it breathes out.
            Self::Sleeps => Pose { eye: &SHUT, up: -(step / 4 % 4 / 2), ..STILL },
            Self::Glad => Pose { eye: &GLAD, fin: (step / 2 % 2) as usize, ..swims(step) },
            Self::Leaps => Pose { eye: &GLAD, ..STILL },
            Self::NoCard | Self::BadCard => {
                let at = step % 32;
                blinks(Pose { eye: if at < 20 { &LOOKS_DOWN } else { &OPEN }, ..STILL }, at == 19 || at == 27)
            }
            Self::WornBattery => {
                let eye = if step % 16 < 11 { &TIRED } else { &SHUT };
                Pose { tail: 0, eye, up: -2 - step / 8 % 2, ..STILL }
            }
            Self::NoFiles => {
                let at = step % 32;
                blinks(Pose { eye: if at < 16 { &LOOKS_DOWN } else { &LOOKS_UP }, ..STILL }, at == 15 || at == 31)
            }
        }
    }

    /// What is beside it.
    const fn thing(self, step: i32) -> Option<&'static Drawing<'static>> {
        match self {
            Self::Rests | Self::Sleeps | Self::Glad | Self::Leaps => None,
            Self::NoCard => Some(&PLACE_OF_CARD),
            Self::BadCard => Some(&BAD_CARD),
            // The last bit of charge comes and goes.
            Self::WornBattery => Some(if step % 8 < 5 { &WORN_BATTERY } else { &EMPTY_BATTERY }),
            Self::NoFiles => Some(&EMPTY_FOLDER),
        }
    }

    /// How far the waves are. They go slowly, and rest.
    const fn waves(self, step: i32, time: u32) -> i32 {
        match self {
            Self::Leaps => (time / SHORT) as i32 / 3,
            Self::Glad => step / 2,
            Self::Sleeps => step / 8,
            Self::Rests | Self::NoCard | Self::BadCard | Self::WornBattery | Self::NoFiles => step / 4,
        }
    }
}

/// How many steps it takes until all of it begins again, and when it blows.
const REST: i32 = 64;
const BLOWS: i32 = 48;

impl Pose {
    fn draw(self, canvas: &mut Canvas<'_>, (x, y): (i32, i32)) {
        let place = (x, y - self.up);
        for part in [&BODY, &TAILS[self.tail], &FINS[self.fin]] {
            part.draw(canvas, place, Ink::Dark);
        }
        self.eye.draw(canvas, place, Ink::Clear);
    }
}

/// Goes from the left to the right, and comes up in the middle.
fn leap(canvas: &mut Canvas<'_>, (x, surface): (i32, i32), step: i32) {
    /// How far under the surface it begins, how far over that it goes, and what stays free over the middle of its body.
    const DEEP: i32 = 20;
    const RISE: i32 = 48;
    const TOP: i32 = 21;
    /// In dots, from one end to the other.
    const FAR: i32 = 56;
    if step < FLIES {
        let rise = RISE.min(surface + DEEP - TOP);
        // It is slow at the top.
        let up = 4 * rise * step * (FLIES - step) / (FLIES * FLIES);
        let place = (x - 6 - FAR / 2 + FAR * step / FLIES, surface + DEEP - up);
        LEAPS[(step * LEAPS.len() as i32 / FLIES) as usize].draw(canvas, place, Ink::Dark);
        return;
    }
    let under = (COMES_UP - (step - FLIES)).max(0) * 6;
    Pose { eye: &GLAD, up: -under, ..STILL }.draw(canvas, (x, surface - FLOATS));
    if under > 0 {
        return;
    }
    // One after the other, and never all of them.
    for ((dx, dy), one) in [(-26, -24), (10, -29), (-4, -34), (24, -23), (-15, -30)].into_iter().zip(0..) {
        let age = (step - FLIES - COMES_UP + 3 * one).rem_euclid(15);
        let long = [0, 1, 2, 3, 2, 1].get(age as usize).copied().unwrap_or(-1);
        for far in 0..=long {
            for (along, down) in [(far, 0), (-far, 0), (0, far), (0, -far)] {
                canvas.dot(x + dx + along, surface + dy + down, Ink::Dark);
            }
        }
    }
}

/// The surface, with nothing of what is under it.
fn water(canvas: &mut Canvas<'_>, surface: i32, step: i32) {
    const WAVES: [i32; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];
    for x in 0..canvas.width() {
        let row = surface + WAVES[(x + step).rem_euclid(12) as usize];
        canvas.fill(Area::new(x, row, 1, canvas.height() - row), Ink::Clear);
        canvas.dot(x, row, Ink::Dark);
        for (under, most, apart) in [(5, 5, 14), (8, 3, 22)] {
            if (x + step / 2 + 3 * under).rem_euclid(apart) < most {
                canvas.dot(x, surface + under, Ink::Dark);
            }
        }
    }
}

/// Nothing is behind it, because it is whole and not only its lines.
fn put(canvas: &mut Canvas<'_>, thing: &Drawing<'_>, x: i32, y: i32) {
    canvas.fill(Area::new(x, y, thing.width(), thing.height()), Ink::Clear);
    canvas.draw(thing, x, y);
}

/// Three letters go up, one after the other, and then there is a rest.
fn snore(canvas: &mut Canvas<'_>, (x, y): (i32, i32), step: i32) {
    for (from, letter, aside, up) in [(0, &SMALL_Z, 0, 0), (1, &SMALL_Z, 4, 7), (2, &LARGE_Z, 8, 15)] {
        if (from..from + 3).contains(&step) {
            canvas.draw(letter, x + aside, y - up);
        }
    }
}

/// The drops over its head as it breathes out.
fn blow(canvas: &mut Canvas<'_>, (x, y): (i32, i32), step: i32) {
    const DROPS: [&[(i32, i32)]; 4] = [
        &[(0, 1), (0, 2)],
        &[(0, 2), (0, 4), (-1, 5), (1, 5)],
        &[(0, 4), (-2, 6), (2, 6), (-4, 5), (4, 5)],
        &[(-4, 4), (4, 4), (-6, 2), (6, 2)],
    ];
    let drops = usize::try_from(step).ok().and_then(|step| DROPS.get(step));
    for (dx, dy) in drops.into_iter().flat_map(|drops| drops.iter()) {
        canvas.fill(Area::new(x + dx, y - dy, 1, 2), Ink::Dark);
    }
}

const SMALL_Z: Drawing<'static> = drawing!("###" "..#" ".#." "###");
const LARGE_Z: Drawing<'static> = drawing!("#####" "...#." "..#.." ".#..." "#####");

#[rustfmt::skip]
const PLACE_OF_CARD: Drawing<'static> = drawing!(
    "##.##.##....."
    "#........#..."
    "..........#.."
    "#..####....#."
    "#.##..##....."
    "......##....#"
    "#....##.....#"
    "#...##......."
    "....##......#"
    "#...........#"
    "#...##......."
    "....##......#"
    "#...........#"
    "#............"
    "............#"
    "##.##.##.##.#"
);
#[rustfmt::skip]
const BAD_CARD: Drawing<'static> = drawing!(
    "#########...."
    "#........#..."
    "#.#.#.#...#.."
    "#.#.#.#....#."
    "#.#.#.#.....#"
    "#...........#"
    "#..##...##..#"
    "#...##.##...#"
    "#....###....#"
    "#....###....#"
    "#...##.##...#"
    "#..##...##..#"
    "#...........#"
    "#...........#"
    "#...........#"
    "#############"
);
#[rustfmt::skip]
const WORN_BATTERY: Drawing<'static> = drawing!(
    "############.########..."
    "#..........#.#......#..."
    "#.###.......#.......#..."
    "#.###........#......####"
    "#.###.........#........#"
    "#.###........#.........#"
    "#.###.......#..........#"
    "#.###........#......####"
    "#.###.........#.....#..."
    "#............#......#..."
    "#...........#.......#..."
    "############.########..."
);
#[rustfmt::skip]
const EMPTY_BATTERY: Drawing<'static> = drawing!(
    "############.########..."
    "#..........#.#......#..."
    "#...........#.......#..."
    "#............#......####"
    "#.............#........#"
    "#............#.........#"
    "#...........#..........#"
    "#............#......####"
    "#.............#.....#..."
    "#............#......#..."
    "#...........#.......#..."
    "############.########..."
);
#[rustfmt::skip]
const EMPTY_FOLDER: Drawing<'static> = drawing!(
    "..#######..............."
    ".#.......#.............."
    ".#........###########..."
    ".#...................#.."
    ".#..####################"
    ".#.#...................#"
    ".#.#......####........#."
    ".#.#.....##..##.......#."
    ".##..........##......#.."
    ".##.........##.......#.."
    ".##.........##......#..."
    ".#..................#..."
    ".#..........##.....#...."
    ".#.................#...."
    "..#################....."
);
