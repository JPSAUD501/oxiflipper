// SPDX-License-Identifier: GPL-3.0-only

//! The same dolphin on the display held upright. It stands in the water, so all of the height is used: the sky over it,
//! what it says in that, and the deep under it down to the ground, where the thing lies that is wrong. It does the same
//! [`moves`](super::moves), and here is what each of them is for one that stands.

use oxiflipper_design::{
    Area, Canvas, Drawing, Ink, LINE, Motion,
    dolphin::{Dolphin, Eye, sine},
    drawing,
};
use oxiflipper_packs::Tail;

use super::{
    FLIES, FLOATS_UP, Hour, Layout, Says, Score, Wonder, World, calf,
    moves::{DIVES, quick, soft},
    sea::{Sea, nearest, turns},
    sparks, things,
};
use crate::{balloon, balloon_size};

const SIZE: f32 = 60.0;
/// Smaller while it leaps, or it would not have room to turn over.
const LEAPS: f32 = 50.0;
/// The row of the surface, and the middle of the body: across, and how far under the surface.
const SURFACE: i32 = 58;
const MIDDLE: f32 = 27.0;
const UNDER: f32 = 8.0;
/// The columns that its body may be in, where one sees nothing of the water behind it.
const BODY: core::ops::RangeInclusive<i32> = 5..=45;
/// From the ground to the lower edge.
const GROUND: i32 = 9;
/// How long it takes after a leap to turn under the water and come up, in milliseconds.
const COMES_BACK: f32 = 1_300.0;

/// All that there is on the whole canvas. Gives the row of the water and how the dolphin is, for the next picture.
pub fn draw(canvas: &mut Canvas<'_>, score: &mut Score, world: World, says: Option<Says<'_>>) -> (f32, Dolphin) {
    let is_still = canvas.moment().motion == Motion::Less;
    for splash in &mut score.splashes[1..] {
        splash.x = match (splash.over, score.leap) {
            // Its breath comes out of the top of its head.
            (1.., _) => {
                splash.over = 15;
                nearest(MIDDLE) as i16 - 3
            }
            (0, Some(_)) => nearest(MIDDLE) as i16 + if splash.x < 0 { -6 } else { 21 },
            (0, None) => nearest(MIDDLE + 0.3 * f32::from(splash.x)) as i16,
        };
    }
    let clock = score.clock;
    let sea = Sea { row: SURFACE, clock, splashes: &score.splashes };
    let ground = canvas.height() - GROUND;
    let dolphin = place(score, &sea, ground, is_still);

    let sky = Area::new(0, LINE, canvas.width(), SURFACE - LINE);
    if says.is_none() {
        match world.hour {
            Hour::Day if score.sparkles => {}
            Hour::Day => canvas.draw(&CLOUD, 58 - ((clock / 1_100) as i32 + 20) % 90, 18),
            // Behind it, where there is room.
            Hour::Morning | Hour::Evening => world.hour.draw(canvas, Area { width: 31, ..sky }, clock),
            Hour::Night => world.hour.draw(canvas, sky, clock),
        }
    }
    if world.is_charging {
        things::steam(canvas, SURFACE, &[6, 40, 58], clock);
    }
    match score.wonder {
        Some((Wonder::Calf, part)) => {
            calf(canvas, &Layout { x: 32.0, row: SURFACE as f32, reach: 0.0, warm: [0; 3] }, part);
        }
        Some((Wonder::Star, part)) => things::star(canvas, sky, part),
        None => {}
    }
    deep(canvas, clock, score.leap.is_none());
    if let Some(thing) = says.and_then(|says| says.thing) {
        // It comes up out of the sand, and is gone in it.
        let thing = thing.drawing(clock);
        let sinks = nearest((1.0 - score.thing) * (thing.height() + 2) as f32);
        let x = canvas.width() - thing.width() - 2 + nearest(0.6 * score.pushed);
        things::put(canvas, thing, x, ground - thing.height() + 3 + sinks);
    }
    bottom(canvas, ground, clock);
    // It is nearer than the ground, so its tail is seen when it goes down there.
    dolphin.draw(canvas);
    bubble(canvas, ground, clock);
    sea.draw_drops(canvas);
    for x in 0..canvas.width() {
        canvas.dot(x, sea.surface(x), Ink::Flip);
    }
    if score.is_asleep {
        things::snores(canvas, (46, nearest(dolphin.at.1) - 22), clock);
    }
    if score.sparkles {
        let places = [(9, 30), (52, 22), (30, 17), (55, 46), (12, 16), (43, 32), (24, 26)];
        sparks(canvas, &places, if is_still { 400 } else { score.time });
    }
    if let Some(says) = says.filter(|_| score.said >= 1.0) {
        let (wide, tall) = balloon_size(says.words);
        // As far over its beak as it comes up when it is glad.
        let at = ((canvas.width() - wide) / 2, SURFACE - 23 - tall);
        balloon(canvas, at.0, at.1, says.words, Some(Tail::CenterBottom));
    }
    (SURFACE as f32, dolphin)
}

/// Where it is and how, with what the water does to it.
fn place(score: &Score, sea: &Sea<'_>, ground: i32, is_still: bool) -> Dolphin {
    let floats = score.dolphin(is_still);
    let (_, up) = floats.at;
    let mut dolphin = stands(floats);
    if !is_still && !score.is_asleep {
        // It keeps its place with the tail.
        dolphin.tail += 7.0 * sine(turns(score.clock, 1_900));
    }
    // Under the water the swell does nothing to it.
    let swell = (1.0 - up.abs() / 14.0).max(0.0);
    dolphin.at.1 += sea.sinks(MIDDLE) * swell;
    let dolphin = score.turned(dolphin);
    let Some(time) = score.leap else { return dolphin };

    let deep = (ground - 26) as f32;
    let (part, back) = (time as f32 / FLIES as f32, (time - FLIES as i32) as f32 / COMES_BACK);
    if part < 0.0 {
        // Down, to have a run. It is there when the leap begins.
        return dolphin.toward(&leap(0.0, deep), soft(1.0 + time as f32 / DIVES.long as f32));
    }
    if part < 1.0 {
        return leap(part, deep);
    }
    if back >= 1.0 {
        return dolphin;
    }
    // Head first along the ground, and up again where it stands: all the way around, and never backwards.
    let way = 0.35 * quick(back) + 0.65 * soft(back);
    let (from, to) = (leap(1.0, deep), dolphin);
    let along = |from: f32, over: f32, to: f32| {
        let left = 1.0 - way;
        from * left * left + 2.0 * over * left * way + to * way * way
    };
    let at = (along(from.at.0, 38.0, to.at.0), along(from.at.1, deep + 22.0, to.at.1));
    let bent = 4.0 * way * (1.0 - way);
    let dolphin = from.toward(&to, way);
    Dolphin { at, bend: dolphin.bend - 62.0 * bent, tail: dolphin.tail + 16.0 * sine(2.0 * back) * bent, ..dolphin }
}

/// What a pose of the one that floats is for one that stands: its tail hangs down, and its head is turned to the right.
fn stands(floats: Dolphin) -> Dolphin {
    let (ahead, up) = floats.at;
    // Its head has a long way up to the sky, and a short one down.
    let nod = if floats.nod < 0.0 { (2.5 * floats.nod).max(-24.0) } else { 1.6 * floats.nod };
    // It does not stand on the ground: the deeper it goes, the more it lies in the water.
    let lies = soft((-up - 8.0) / 20.0);
    Dolphin {
        at: (MIDDLE + 0.3 * ahead + 5.0 * lies, SURFACE as f32 + UNDER - up),
        size: SIZE - 10.0 * lies,
        heading: 82.0 + 0.4 * (floats.heading - FLOATS_UP) - 48.0 * lies,
        bend: 16.0 + 0.5 * (floats.bend - 14.0),
        tail: -12.0 + floats.tail,
        nod: nod - 52.0 * (1.0 - lies),
        ..floats
    }
}

/// Straight up out of the water, over at the top, and straight down.
fn leap(part: f32, deep: f32) -> Dolphin {
    /// The middle of its body at the top.
    const TOP: f32 = 34.0;
    /// In dots, from one end to the other.
    const FAR: f32 = 26.0;
    let over = 4.0 * part * (1.0 - part);
    let (x, y) = (20.0 + FAR * part, deep - (deep - TOP) * over);
    let heading = 86.0 - 172.0 * soft((part - 0.2) / 0.6);
    let tail = 20.0 * sine(part * 1.5 + 0.25);
    Dolphin { heading, bend: 20.0 + 40.0 * over, tail, fin: 25.0, eye: Eye::GLAD, ..Dolphin::new(x, y, LEAPS) }
}

/// All that goes to and fro: from 0 to 2.
fn sway(at: i32) -> i32 {
    const SWAYS: [u8; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];
    SWAYS[at.rem_euclid(12) as usize].into()
}

/// How the water looks under its surface: short lines, fewer and fewer of them.
fn deep(canvas: &mut Canvas<'_>, clock: u32, has_body: bool) {
    let drift = (clock / 480) as i32;
    for (under, most, apart) in [(5, 5, 14), (9, 3, 22), (17, 4, 37), (28, 2, 29), (41, 3, 53)] {
        for x in (0..canvas.width()).filter(|x| (x + drift + 3 * under).rem_euclid(apart) < most) {
            if !(has_body && BODY.contains(&x)) {
                canvas.dot(x, SURFACE + under, Ink::Dark);
            }
        }
    }
}

/// The ground, and what grows there and bends with the water.
fn bottom(canvas: &mut Canvas<'_>, ground: i32, clock: u32) {
    canvas.fill(Area::new(0, ground + 1, canvas.width(), canvas.height() - ground - 1), Ink::Clear);
    for x in 0..canvas.width() {
        canvas.dot(x, ground + sway(x / 3) / 2, Ink::Dark);
        if x % 11 == 4 {
            canvas.dot(x, ground + 3 + x % 4, Ink::Dark);
        }
    }
    let bends = (clock / 320) as i32;
    for (x, tall) in [(3, 9), (6, 17), (9, 12)] {
        for up in 0..tall {
            canvas.dot(x + sway(up + bends + x) - 1, ground - up, Ink::Dark);
        }
    }
}

/// One at a time comes up from the ground, and is gone at the surface.
fn bubble(canvas: &mut Canvas<'_>, ground: i32, clock: u32) {
    let up = ((clock / 80) as i32 + 24) % 90;
    let y = ground - 4 - up;
    if y > SURFACE + 3 {
        canvas.draw(if up < 30 { &SMALL_BUBBLE } else { &BUBBLE }, 53 + sway(up / 2), y);
    }
}

const SMALL_BUBBLE: Drawing<'static> = drawing!(".#." "#.#" ".#.");
const BUBBLE: Drawing<'static> = drawing!(".##." "#..#" "#..#" ".##.");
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
