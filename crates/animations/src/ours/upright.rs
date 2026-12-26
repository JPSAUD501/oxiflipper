// SPDX-License-Identifier: GPL-3.0-only

//! The same dolphin on the display held upright. It stands in the water, so all of the height is used: the sky over it,
//! what it says in that, and the deep under it down to the ground, where the things lie that something is wrong with.

mod parts;

use oxiflipper_design::{Area, Canvas, Drawing, Ink, Motion, drawing};
use oxiflipper_packs::Tail;

use super::{LARGE_Z, LEAPS, Ours, Part, SMALL_Z, put};
use crate::{balloon, balloon_size};
use parts::{CHEST, EYES, FINS, GLAD, HEADS, LOOKS_DOWN, LOOKS_UP, OPEN, SHUT, STEEP, TAILS, TIRED};

/// How long a step takes, in milliseconds, and how long the picture stays when a person asked for less motion.
const STEP: u32 = 80;
const CALM: u32 = 12 * STEP;

/// The row of the surface, and the middle of the body: across, and how far under the surface.
const SURFACE: i32 = 58;
const MIDDLE: i32 = 27;
const UNDER: i32 = 8;
/// The columns that its body may be in, where one sees nothing of the water behind it.
const BODY: core::ops::RangeInclusive<i32> = 5..=45;
/// From the ground to the lower edge.
const GROUND: i32 = 9;

/// How many steps it is in the air, and how many it takes to come up after that.
const FLIES: i32 = 20;
const COMES_UP: i32 = 7;

/// The tail and how far the body is over its place, while it treads.
const TREADS: [(usize, i32); 16] = [
    (2, 0),
    (3, 0),
    (3, 0),
    (4, 1),
    (4, 1),
    (4, 2),
    (3, 2),
    (3, 2),
    (2, 1),
    (1, 1),
    (1, 0),
    (0, 0),
    (0, 1),
    (0, 1),
    (1, 1),
    (1, 0),
];

const DOWN: usize = 0;
const AHEAD: usize = 1;
const UP: usize = 2;

/// How the dolphin is in one step.
#[derive(Clone, Copy)]
struct Pose {
    head: usize,
    tail: usize,
    fin: usize,
    eye: &'static Part,
    /// How far it is over its place, or under it.
    up: i32,
}

/// How many steps it takes until all that it does at rest begins again, and when it blows.
const REST: i32 = 208;
const BLOWS: i32 = 168;

/// `time` is in milliseconds, and goes on for as long as it does this.
pub fn draw(ours: Ours, canvas: &mut Canvas<'_>, time: u32, words: Option<&str>) {
    let is_calm = canvas.moment().motion == Motion::Less;
    let step = (if is_calm { time / CALM * CALM } else { time } / STEP) as i32;
    let ground = canvas.height() - GROUND;
    match ours {
        Ours::Sleeps => night(canvas, step),
        Ours::Rests | Ours::Glad if words.is_none() => canvas.draw(&CLOUD, 58 - (step / 14 + 20) % 90, 18),
        _ => {}
    }
    deep(canvas, step, ours != Ours::Leaps);
    if ours == Ours::Leaps {
        // There the level is below it, so one does not see down to the ground.
        leap(canvas, if is_calm { step + FLIES + COMES_UP } else { step });
    } else {
        bottom(canvas, ground, step);
        pose(ours, step).draw(canvas, (MIDDLE, SURFACE + UNDER));
    }
    if ours == Ours::Rests {
        // Out of the top of its head, as high as there is sky.
        drops(canvas, (MIDDLE - 3, SURFACE - 14), step % REST - BLOWS - 6);
    }
    bubble(canvas, ground, step);
    if let Some(thing) = ours.thing((time / super::STEP) as i32) {
        put(canvas, thing, canvas.width() - thing.width() - 2, ground - thing.height() + 2);
    }
    for x in 0..canvas.width() {
        canvas.dot(x, SURFACE + wave(x + step / 3), Ink::Flip);
    }
    if let Some(words) = words {
        let (wide, tall) = balloon_size(words);
        // As far over its beak as it comes up when it is glad.
        balloon(canvas, (canvas.width() - wide) / 2, SURFACE - 23 - tall, words, Some(Tail::CenterBottom));
    }
}

fn pose(ours: Ours, step: i32) -> Pose {
    let (tail, up) = TREADS[(step % 16) as usize];
    let treads = Pose { head: AHEAD, tail, fin: 0, eye: &OPEN, up };
    match ours {
        Ours::Rests => {
            let at = step % REST;
            let is_still = !(0..64).contains(&at) && !(112..144).contains(&at);
            let pose = if is_still { Pose { tail: 2, up: 0, ..treads } } else { treads };
            match at {
                90 | 91 | 150 | 151 | BLOWS => Pose { eye: &SHUT, ..pose },
                _ if (BLOWS..BLOWS + 26).contains(&at) => Pose { head: UP, eye: &LOOKS_UP, ..pose },
                _ => pose,
            }
        }
        // It hangs in the water, and goes down as it breathes out.
        Ours::Sleeps => {
            let breath = [0, 0, 1, 1, 2, 2, 2, 1, 1, 0][(step / 5 % 10) as usize];
            Pose { eye: &SHUT, tail: 2, up: -2 - breath, ..treads }
        }
        Ours::Glad => {
            let (tail, _) = TREADS[(2 * step % 16) as usize];
            let fin = [0, 1, 2, 2, 1, 0][(step / 2 % 6) as usize];
            let up = [0, 1, 3, 4, 4, 3, 1, 0][(step % 8) as usize];
            Pose { head: UP, eye: &GLAD, tail, fin, up }
        }
        Ours::Leaps => Pose { eye: &GLAD, head: UP, ..treads },
        // At the thing on the ground, and at the person.
        Ours::NoCard | Ours::BadCard | Ours::NoFiles => {
            match step % 100 {
                // The eye shuts while the head turns.
                12 | 72 => Pose { eye: &SHUT, ..treads },
                13..72 => Pose { head: DOWN, eye: &LOOKS_DOWN, ..treads },
                _ => treads,
            }
        }
        Ours::WornBattery => {
            let (tail, up) = TREADS[(step / 3 % 16) as usize];
            let eye = if step % 50 < 38 { &TIRED } else { &SHUT };
            Pose { eye, tail, up: up - 4, ..treads }
        }
    }
}

impl Pose {
    fn draw(self, canvas: &mut Canvas<'_>, (x, y): (i32, i32)) {
        let y = y - self.up;
        for part in [&HEADS[self.head], &CHEST, &TAILS[self.tail], &FINS[self.fin]] {
            part.draw(canvas, (x, y), Ink::Dark);
        }
        let (across, down) = EYES[self.head];
        self.eye.draw(canvas, (x + across, y + down), Ink::Clear);
    }
}

/// Straight up out of the water, over at the top, and straight down. Then it comes up, with sparks around it.
fn leap(canvas: &mut Canvas<'_>, step: i32) {
    /// The middle of its body as it begins and at the top.
    const FROM: i32 = SURFACE + 40;
    const TOP: i32 = 34;
    /// In dots, from one end to the other.
    const FAR: i32 = 22;
    /// The steps in which it turns over.
    const TURNS: core::ops::Range<i32> = 6..14;
    let left = 22;
    if step < FLIES {
        // It is slow at the top.
        let up = 4 * (FROM - TOP) * step * (FLIES - step) / (FLIES * FLIES);
        let part = match step {
            _ if step < TURNS.start => &STEEP[0],
            _ if step >= TURNS.end => &STEEP[1],
            _ => &LEAPS[((step - TURNS.start) * LEAPS.len() as i32 / (TURNS.end - TURNS.start)) as usize],
        };
        part.draw(canvas, (left + FAR * step / FLIES, FROM - up), Ink::Dark);
        drops(canvas, (left + 4, SURFACE), step - 4);
        drops(canvas, (left + FAR, SURFACE), step - 16);
        return;
    }
    drops(canvas, (left + FAR, SURFACE), step - 16);
    let under = (COMES_UP - (step - FLIES)).max(0) * 9;
    let pose = pose(if under > 0 { Ours::Leaps } else { Ours::Glad }, step);
    Pose { up: pose.up - under, ..pose }.draw(canvas, (MIDDLE, SURFACE + UNDER));
    if under > 0 {
        return;
    }
    // One after the other, and never all of them.
    let sky = [(9, 30), (52, 22), (30, 15), (55, 44), (12, 13), (43, 32), (24, 26)];
    for ((x, y), one) in sky.into_iter().zip(0..) {
        let age = (step - FLIES - COMES_UP + 5 * one).rem_euclid(21);
        let long = [0, 1, 2, 3, 3, 2, 1, 0].get(age as usize).copied().unwrap_or(-1);
        for far in 0..=long {
            for (along, down) in [(far, 0), (-far, 0), (0, far), (0, -far)] {
                canvas.dot(x + along, y + down, Ink::Dark);
            }
        }
    }
}

/// Water that is thrown up from here. Each drop flies on its own, and falls back.
fn drops(canvas: &mut Canvas<'_>, (x, y): (i32, i32), step: i32) {
    /// How far each goes aside and up in a step, in eighths of a dot.
    const DROPS: [(i32, i32); 7] = [(-9, 22), (-5, 32), (-3, 40), (1, 44), (4, 37), (7, 29), (10, 20)];
    for (aside, fast) in DROPS {
        let up = fast * step - 3 * step * step;
        if step > 0 && up > 0 {
            canvas.fill(Area::new(x + aside * step / 8, y - up / 8, 1, 2), Ink::Dark);
        }
    }
}

/// The waves, and all else that goes to and fro: from 0 to 2.
fn wave(at: i32) -> i32 {
    const WAVES: [u8; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];
    WAVES[at.rem_euclid(12) as usize].into()
}

/// How the water looks under its surface: short lines, fewer and fewer of them.
fn deep(canvas: &mut Canvas<'_>, step: i32, has_body: bool) {
    for (under, most, apart) in [(5, 5, 14), (9, 3, 22), (17, 4, 37), (28, 2, 29), (41, 3, 53)] {
        for x in (0..canvas.width()).filter(|x| (x + step / 6 + 3 * under).rem_euclid(apart) < most) {
            if !(has_body && BODY.contains(&x)) {
                canvas.dot(x, SURFACE + under, Ink::Dark);
            }
        }
    }
}

/// The ground, and what grows there and bends with the water.
fn bottom(canvas: &mut Canvas<'_>, ground: i32, step: i32) {
    for x in 0..canvas.width() {
        canvas.dot(x, ground + wave(x / 3) / 2, Ink::Dark);
        if x % 11 == 4 {
            canvas.dot(x, ground + 3 + x % 4, Ink::Dark);
        }
    }
    for (x, tall) in [(3, 9), (6, 17), (9, 12)] {
        for up in 0..tall {
            canvas.dot(x + wave(up + step / 4 + x) - 1, ground - up, Ink::Dark);
        }
    }
}

/// One at a time comes up from the ground, and is gone at the surface.
fn bubble(canvas: &mut Canvas<'_>, ground: i32, step: i32) {
    let up = (step + 24) % 90;
    let y = ground - 4 - up;
    if y > SURFACE + 3 {
        canvas.draw(if up < 30 { &SMALL_BUBBLE } else { &BUBBLE }, 53 + wave(up / 2), y);
    }
}

/// The moon and a few stars, one of which is brighter for a while. Three letters go up from it, and then there is a rest.
fn night(canvas: &mut Canvas<'_>, step: i32) {
    canvas.draw(&MOON, 9, 16);
    for ((x, y), one) in [(30, 15), (24, 31), (57, 20), (41, 23), (5, 40)].into_iter().zip(0..) {
        let long = i32::from((step / 6 + 3 * one) % 15 == 7);
        for (dx, dy) in [(0, 0), (long, 0), (-long, 0), (0, long), (0, -long)] {
            canvas.dot(x + dx, y + dy, Ink::Dark);
        }
    }
    for one in 0..3 {
        let up = (step + 20) % 60 - 9 * one;
        if (0..32).contains(&up) {
            canvas.draw(if up < 14 { &SMALL_Z } else { &LARGE_Z }, 45 + up / 3 + wave(up / 2) / 2, 46 - up);
        }
    }
}

const SMALL_BUBBLE: Drawing<'static> = drawing!(".#." "#.#" ".#.");
const BUBBLE: Drawing<'static> = drawing!(".##." "#..#" "#..#" ".##.");
#[rustfmt::skip]
const MOON: Drawing<'static> = drawing!(
    "....##......"
    "..###......."
    ".####......."
    ".###........"
    "####........"
    "####........"
    "####........"
    "#####......."
    ".#####.....#"
    ".##########."
    "..#########."
    "...#######.."
    ".....###...."
);
#[rustfmt::skip]
const CLOUD: Drawing<'static> = drawing!(
    ".........####............"
    ".......##....#..###......"
    "......#.......##...#....."
    "..####..............#...."
    ".#...................##.."
    "#......................#."
    "#.......................#"
    ".#......................#"
    "..######################."
);
