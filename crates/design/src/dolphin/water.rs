// SPDX-License-Identifier: GPL-3.0-only

//! The water that the dolphin is in, wherever that is. It has a swell that carries whatever floats, whatever falls into it
//! makes a ring that runs away from there, and the surface goes around a body: it heaps up before what swims, and runs away
//! behind it. What is under the surface is not seen. All of it comes from the time alone, so nothing has to be kept from
//! one picture to the next.

use core::ops::Range;

use oxiflipper_stays::Stays;

use super::{BACK_CUT, BELLY_CUT, Dolphin, PIECES, Spine, far, sine};
use crate::{Area, Canvas, HEIGHT, Ink, WIDTH};

/// Where a body goes through the surface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wading {
    /// Where the water meets it first, and where it closes behind it, in dots. What faces left has the first one there.
    pub front: f32,
    pub back: f32,
    /// How much it pushes the water: 0 for what only floats, and 1 for what swims.
    pub pace: f32,
}

/// How far the waves behind it go, how long one of them is, and how high the first one.
const WAKE: f32 = 46.0;
const LONG: f32 = 15.0;
const HIGH: f32 = 1.5;

impl Wading {
    /// Something that only floats, by its middle and how far it goes to each side.
    pub const fn floats(x: f32, half: f32) -> Self {
        Self { front: x + half, back: x - half, pace: 0.0 }
    }

    /// Whether it lies in the water here.
    pub fn covers(&self, x: f32) -> bool {
        (self.front.min(self.back)..=self.front.max(self.back)).contains(&x)
    }

    /// How much higher the surface is here because of it, in dots. `round` is how often the waves behind it went by, and only
    /// what is not whole of it counts.
    pub fn lifts(&self, x: f32, round: f32) -> f32 {
        let way = if self.front < self.back { -1.0 } else { 1.0 };
        let (ahead, behind) = ((x - self.front) * way, (self.back - x) * way);
        // The water climbs a little on everything.
        let climbs = 0.8 * (1.0 - self.pace) * (hill(ahead / 4.0) + hill(behind / 4.0));
        let heaps = self.pace * 2.6 * hill((ahead - 1.0) / 8.0);
        if behind <= 0.0 || behind >= WAKE {
            return climbs + heaps;
        }
        let left = 1.0 - behind / WAKE;
        climbs + heaps - self.pace * HIGH * left * left * sine(behind / LONG - round) * (behind / 4.0).min(1.0)
    }
}

/// 1 in the middle, and 0 from 1 on to both sides.
fn hill(far: f32) -> f32 {
    let left = (1.0 - far * far).max(0.0);
    left * left
}

impl Dolphin {
    /// Where it goes through the water when the surface is at this height, and nothing when all of it is over it or under.
    pub fn wades(&self, surface: f32) -> Option<Wading> {
        let mut spine = Spine::STRAIGHT;
        spine.bend(self);
        let place = |piece: usize, up: f32| spine.place(piece as f32 / PIECES as f32, up);
        let is_cut = |piece: &usize| {
            let (back, belly) = (place(*piece, far(&BACK_CUT, *piece)).1, place(*piece, -far(&BELLY_CUT, *piece)).1);
            back.min(belly) < surface && back.max(belly) > surface
        };
        let (mut first, mut last, mut count) = (None, 0, 0);
        for piece in (0..=PIECES).filter(is_cut) {
            first = first.or(Some(piece));
            (last, count) = (piece, count + 1);
        }
        let first = first?;
        // One that stands in it is as wide there as its body is thick.
        let sides = |piece: usize| {
            let (back, belly) = (place(piece, far(&BACK_CUT, piece)).0, place(piece, -far(&BELLY_CUT, piece)).0);
            (back.min(belly), back.max(belly))
        };
        let ((left, right), (other_left, other_right)) = (sides(first), sides(last));
        let (left, right) = (left.min(other_left), right.max(other_right));
        let (front, back) = if self.width < 0.0 { (left, right) } else { (right, left) };
        // What dives or leaps goes through it with a small part of itself, and moves less of it to the side.
        let pace = (count as f32 / (PIECES as f32 * 0.4)).min(1.0);
        Some(Wading { front, back, pace })
    }
}

/// How often drops fall, in dots for each second twice: a drop goes up 14 dots in less than half a second.
const FALLS: f32 = 190.0;

/// Where something hit the water, or water was blown up.
#[derive(Clone, Copy, Stays)]
pub struct Splash {
    /// By the clock of the [`Sea`].
    pub at: u32,
    pub x: i16,
    /// So far over the water, when it is breath and not a hit.
    pub over: u8,
    /// From 1 to 3. None at all is 0.
    pub strength: u8,
}

impl Splash {
    pub const NONE: Self = Self { at: 0, x: 0, over: 0, strength: 0 };
    /// After this the water is as before, in milliseconds.
    const LASTS: u32 = 1_600;

    pub fn is_on(&self, clock: u32) -> bool {
        self.strength > 0 && clock.wrapping_sub(self.at) < Self::LASTS
    }
}

/// How far each kind of its waves is on its way.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tide {
    /// Of the swell, of the shorter one that comes across it, and of what is behind a body: how often each went by, and only
    /// what is not whole of it counts.
    pub swell: f32,
    pub across: f32,
    pub wakes: f32,
    /// How many dots the small waves went, and the marks under the surface.
    pub waves: i32,
    pub marks: [i32; Mark::ALL.len()],
}

impl Tide {
    /// How long each takes to go by, in milliseconds.
    pub const SWELL: u32 = 5_200;
    pub const ACROSS: u32 = 3_700;
    pub const WAKES: u32 = 1_900;
    /// For each dot of the small waves.
    pub const WAVES: u32 = 240;

    pub fn at(clock: u32) -> Self {
        Self {
            swell: turns(clock, Self::SWELL),
            across: turns(clock, Self::ACROSS),
            wakes: turns(clock, Self::WAKES),
            waves: (clock / Self::WAVES) as i32,
            marks: Mark::ALL.map(|mark| (clock / Self::WAVES) as i32 / mark.slower),
        }
    }
}

/// Short lines under the surface. The deeper they are the shorter, and the slower they go.
pub struct Mark {
    under: i32,
    long: i32,
    pub apart: i32,
    pub slower: i32,
}

impl Mark {
    pub const ALL: [Self; 4] = [
        Self { under: 5, long: 6, apart: 17, slower: 1 },
        Self { under: 8, long: 4, apart: 23, slower: 2 },
        Self { under: 12, long: 3, apart: 19, slower: 3 },
        Self { under: 15, long: 2, apart: 29, slower: 4 },
    ];
}

/// One wave that is larger than all others, or none when it is not high: its middle, how high it is, and how far it goes to
/// each side.
#[derive(Clone, Copy, Debug)]
pub struct Large {
    pub middle: f32,
    pub high: f32,
    pub wide: f32,
}

impl Large {
    pub const NONE: Self = Self { middle: 0.0, high: 0.0, wide: 1.0 };

    /// How much higher the surface is here because of it.
    pub fn lifts(&self, x: f32) -> f32 {
        self.high * hill((x - self.middle) / self.wide)
    }
}

#[derive(Clone, Copy)]
pub struct Sea<'a> {
    /// The row of the surface, when it is calm.
    pub row: i32,
    /// In milliseconds. It stands still while the water does.
    pub clock: u32,
    pub tide: Tide,
    pub large: Large,
    pub splashes: &'a [Splash],
    /// What lies in it.
    pub wading: &'a [Option<Wading>],
    /// Up to this column all of it is dark, where it shows how far something is.
    pub dark_to: i32,
}

impl<'a> Sea<'a> {
    pub fn new(row: i32, clock: u32, splashes: &'a [Splash]) -> Self {
        Self { row, clock, tide: Tide::at(clock), large: Large::NONE, splashes, wading: &[], dark_to: 0 }
    }

    /// How far the surface is under its row here, in dots.
    pub fn sinks(&self, x: f32) -> f32 {
        let swell = 1.5 * sine(x / 104.0 + self.tide.swell) + 0.5 * sine(x / 37.0 - self.tide.across);
        let hits = self.splashes.iter().filter(|splash| splash.over == 0 && splash.is_on(self.clock));
        hits.fold(swell - self.large.lifts(x), |sum, splash| sum + ring(splash, x, self.clock.wrapping_sub(splash.at)))
    }

    /// Which way something as long as a dolphin lies on it, in degrees.
    pub fn slope(&self, x: f32) -> f32 {
        // Small enough that the angle is as good as its tangent.
        (self.sinks(x - 12.0) - self.sinks(x + 12.0)) / 24.0 * 57.3
    }

    /// The row of the surface here, with all its waves.
    pub fn surface(&self, x: i32) -> i32 {
        const WAVES: [i8; 12] = [-1, -1, -1, -1, 0, 0, 1, 1, 1, 1, 0, 0];
        let wave = WAVES[(x + self.tide.waves).rem_euclid(12) as usize];
        let lifts: f32 = self.wading.iter().flatten().map(|body| body.lifts(x as f32, self.tide.wakes)).sum();
        // Along a body it is smooth, and what moves it hides the small waves.
        let small = if self.is_covered(x) { 0.0 } else { f32::from(wave) * 0.7 / (1.0 + lifts.abs()) };
        self.row + 1 + nearest(self.sinks(x as f32) + small - lifts)
    }

    /// Whether something lies in it here.
    fn is_covered(&self, x: i32) -> bool {
        self.wading.iter().flatten().any(|body| body.covers(x as f32))
    }

    /// The surface, and nothing of what is under it. What lies in the water is drawn before.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        self.draw_in(canvas, 0..canvas.width());
    }

    /// The same in some of the columns.
    pub fn draw_in(&self, canvas: &mut Canvas<'_>, columns: Range<i32>) {
        let rows = self.rows(canvas);
        for x in columns.start.max(0)..columns.end.min(canvas.width()) {
            let row = rows[x as usize + 1];
            let water = if x < self.dark_to { Ink::Dark } else { Ink::Clear };
            canvas.fill(Area::new(x, row, 1, canvas.height() - row), water);
            draw_line(canvas, x, &rows);
            // Under a large wave they are higher, too.
            let deep = self.row - nearest(0.7 * self.large.lifts(x as f32));
            for (mark, went) in Mark::ALL.iter().zip(self.tide.marks) {
                let is_there = (x + went + 3 * mark.under).rem_euclid(mark.apart) < mark.long;
                if is_there && deep + mark.under > row + 1 {
                    canvas.dot(x, deep + mark.under, Ink::Dark);
                }
            }
        }
    }

    /// The surface alone, where one sees what is under it as well. It ends at what lies in the water.
    pub fn draw_cut(&self, canvas: &mut Canvas<'_>) {
        let rows = self.rows(canvas);
        for x in (0..canvas.width()).filter(|x| !self.is_covered(*x)) {
            draw_line(canvas, x, &rows);
        }
    }

    /// The row of the surface in each column, from the one before the first of them to the one after the last.
    fn rows(&self, canvas: &Canvas<'_>) -> Rows {
        let width = canvas.width();
        // It climbs onto what is just over it: there is no light between the two.
        let climbs = |x: i32| {
            let row = self.surface(x);
            let is_near = !self.is_covered(x) && !canvas.is_dark(x, row - 1) && canvas.is_dark(x, row - 2);
            if is_near { row - 1 } else { row }
        };
        let mut rows = [0; _];
        for (row, x) in rows.iter_mut().zip(-1..=width) {
            *row = climbs(x);
        }
        // No dot of it stands alone.
        for x in 1..=width.max(0) as usize {
            if rows[x - 1] == rows[x + 1] {
                rows[x] = rows[x - 1];
            }
        }
        rows
    }

    /// The drops, and the water around somebody who is drawn already, in some of the columns.
    pub fn draw_around(&self, canvas: &mut Canvas<'_>, dolphin: Option<&Dolphin>, columns: Range<i32>) {
        self.draw_drops(canvas);
        let wades = dolphin.and_then(|dolphin| dolphin.wades((self.row + 1) as f32 + self.sinks(dolphin.at.0)));
        Sea { wading: &[wades], ..*self }.draw_in(canvas, columns);
    }

    /// The drops of every splash. What the water covers is drawn before it.
    pub fn draw_drops(&self, canvas: &mut Canvas<'_>) {
        for splash in self.splashes.iter().filter(|splash| splash.is_on(self.clock)) {
            let time = self.clock.wrapping_sub(splash.at) as f32 / 1000.0;
            let strength = f32::from(splash.strength);
            let is_breath = splash.over > 0;
            let count = if is_breath { 9 } else { 3 * i32::from(splash.strength) };
            for drop in 0..count {
                // From -1 on the left to 1 on the right, and no two of them alike.
                let aside = (2 * drop + 1 - count) as f32 / count as f32;
                let own = (drop * 37 % 11) as f32 / 11.0;
                let (across, up) = if is_breath {
                    (aside * 17.0, 40.0 + 26.0 * own)
                } else {
                    (aside * (12.0 + 9.0 * strength), 24.0 + (10.0 + 12.0 * own) * strength)
                };
                // Breath comes for a moment, and not at once.
                let time = if is_breath { time - own * 0.2 } else { time };
                let over = f32::from(splash.over) + up * time - FALLS / 2.0 * time * time;
                if time < 0.0 || over < 0.0 {
                    continue;
                }
                let (x, y) = (f32::from(splash.x) + across * time, self.row as f32 - over);
                // What is fast is long.
                let is_long = (up - FALLS * time).abs() > 28.0;
                let wide = if splash.strength > 2 && own > 0.5 { 2 } else { 1 };
                let long = if is_long { 2 } else { 1 };
                canvas.fill(Area::new(nearest(x), nearest(y), wide, long), Ink::Dark);
            }
        }
    }

    /// What runs off somebody who is in the air: a drop that left there so many milliseconds ago.
    pub fn draw_drop(&self, canvas: &mut Canvas<'_>, (x, y): (f32, f32), ago: f32) {
        let time = ago / 1000.0;
        let long = if time > 0.12 { 2 } else { 1 };
        canvas.fill(Area::new(nearest(x), nearest(y + FALLS / 2.0 * time * time), 1, long), Ink::Dark);
    }
}

type Rows = [i32; if WIDTH > HEIGHT { WIDTH } else { HEIGHT } + 2];

/// The surface in this column. Where it is steep it has no gaps.
fn draw_line(canvas: &mut Canvas<'_>, x: i32, rows: &Rows) {
    let (before, row) = (rows[x as usize], rows[x as usize + 1]);
    let (top, bottom) = (row.min(before + 1), row.max(before - 1));
    canvas.fill(Area::new(x, top, 1, bottom - top + 1), Ink::Dark);
}

/// Runs away from where it began, and gets lower as it does.
fn ring(splash: &Splash, x: f32, age: u32) -> f32 {
    const PACE: f32 = 42.0;
    const LONG: f32 = 15.0;
    let time = age as f32 / 1000.0;
    let behind = PACE * time - (x - f32::from(splash.x)).abs();
    let left = 1.0 - age as f32 / Splash::LASTS as f32;
    // Where it was hit the water jumps up, and falls back.
    let jumps = f32::from(splash.strength) * hill((x - f32::from(splash.x)) / 7.0) * sine((time / 0.7).min(0.5));
    if !(0.0..2.0 * LONG).contains(&behind) || left <= 0.0 {
        return -1.6 * jumps;
    }
    // The first of the two waves is the high one, and nothing begins with a step.
    let edge = 1.0 - behind / (2.0 * LONG);
    -(0.6 + 0.9 * f32::from(splash.strength)) * left * edge * sine(behind / LONG) - 1.6 * jumps
}

/// How often this time went by, without what is whole: it stays small enough to be exact.
pub fn turns(clock: u32, each: u32) -> f32 {
    (clock % each) as f32 / each as f32
}

#[inline(never)]
pub fn nearest(number: f32) -> i32 {
    (if number < 0.0 { number - 0.5 } else { number + 0.5 }) as i32
}
