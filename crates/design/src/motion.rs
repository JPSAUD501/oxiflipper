// SPDX-License-Identifier: GPL-3.0-only

//! What moves, and how. The display takes a moment to change a dot, so everything goes in few and large steps. None of
//! it keeps a key waiting: whatever is on its way when a key goes down gives way to what the key does.

use crate::{
    Drawing,
    brand::{MARK, WORDMARK},
    canvas::{Area, Canvas},
    dolphin::{
        Dolphin, Eye, sine,
        water::{Sea, Splash, nearest},
    },
    drawing,
    frame::Ink,
};

/// How long one step of anything that moves takes, in milliseconds. The shell draws the picture again as often.
pub(crate) const STEP: u32 = 80;

/// How long the start takes, in milliseconds.
pub const START: u32 = 19 * STEP;
/// How long the picture takes to close when the device goes off, in milliseconds.
pub const CLOSING: u32 = 6 * STEP;

const FIN: Drawing<'static> = drawing!(
    "##......"
    ".###...."
    ".#####.."
    ".######."
    "########"
);

/// The surface of calm water, from its top.
fn ripple(at: i32) -> i32 {
    i32::from(at.rem_euclid(12) >= 6 && at.rem_euclid(12) < 10)
}

/// One leap out of the water, from the left to the right.
struct Leap {
    /// How large the dolphin is, and how deep its middle when nothing of it is to be seen.
    size: f32,
    deep: f32,
    from: f32,
    to: f32,
    /// The row of the water.
    sea: i32,
    /// How far over the water its middle gets.
    height: f32,
    /// In milliseconds.
    long: u32,
    /// How hard it goes through the water, out of it and in again.
    hits: [u8; 2],
}

impl Leap {
    /// Where its middle is, `at` from 0 to 1.
    fn middle(&self, at: f32) -> (f32, f32) {
        let rise = self.height + self.deep;
        (self.from + (self.to - self.from) * at, self.sea as f32 + self.deep - rise * 4.0 * at * (1.0 - at))
    }

    /// It points where it goes, and bends the other way as it goes in.
    fn dolphin(&self, time: u32) -> Option<Dolphin> {
        let at = (time < self.long).then(|| time as f32 / self.long as f32)?;
        let (x, y) = self.middle(at);
        // As steep as its way is at both ends, but it never stands on its beak.
        let steep = 4.0 * (self.height + self.deep) / (self.to - self.from).max(1.0);
        let most = (30.0 + 26.0 * steep).min(68.0);
        let pose = Dolphin::new(x, y, self.size);
        Some(Dolphin {
            heading: most * (1.0 - 2.0 * at),
            bend: 48.0,
            tail: 20.0 * sine(at * 1.5 + 0.25),
            fin: 25.0,
            eye: Eye::GLAD,
            ..pose
        })
    }

    /// The water where it comes out and where it goes in again, `time` after this leap began. The one before it began so
    /// long before, if there was one.
    fn splashes(&self, clock: u32, time: u32, each: Option<u32>) -> [Splash; 2] {
        // The part of its way at which its middle is as high as the water.
        let part = self.deep / (self.height + self.deep) / 3.2;
        [(part, self.hits[0]), (1.0 - part, self.hits[1])].map(|(at, strength)| {
            let hits = (at * self.long as f32) as u32;
            let ago = time.checked_sub(hits).or_else(|| Some(time + each?.checked_sub(hits)?)).filter(|ago| *ago <= clock);
            ago.map_or(Splash::NONE, |ago| {
                Splash { at: clock - ago, x: nearest(self.middle(at).0) as i16, over: 0, strength }
            })
        })
    }

    /// All of it, with the water, which is dark up to the column `done`.
    fn draw(&self, canvas: &mut Canvas<'_>, clock: u32, time: u32, each: Option<u32>, done: i32) {
        let splashes = self.splashes(clock, time, each);
        let sea = Sea::new(self.sea, clock, &splashes);
        let dolphin = self.dolphin(time);
        if let Some(dolphin) = dolphin {
            dolphin.draw(canvas);
        }
        sea.draw_drops(canvas);
        let wades = dolphin.and_then(|dolphin| dolphin.wades(self.sea as f32 + 1.0 + sea.sinks(dolphin.at.0)));
        Sea { wading: &[wades], dark_to: done, ..sea }.draw(canvas);
    }
}

/// The device starts: the dolphin leaps over the sea, and leaves the name behind it.
pub(crate) fn draw_start(canvas: &mut Canvas<'_>, age: u32) {
    let portrait = canvas.is_portrait();
    let (width, sea_row) = (canvas.width(), canvas.height() - if portrait { 26 } else { 10 });
    let leap = Leap {
        size: 34.0,
        deep: 16.0,
        from: -6.0,
        to: (width + 6) as f32,
        sea: sea_row,
        height: if portrait { 52.0 } else { 36.0 },
        long: 12 * STEP,
        hits: [2, 3],
    };
    let seen = leap.dolphin(age).map_or(width, |dolphin| nearest(dolphin.at.0) - 16);
    // In portrait it takes two lines: "Oxi" and "flipper".
    const FIRST: i32 = 23;
    let parts: &[(i32, i32, i32, i32)] = &if portrait {
        [(0, FIRST, (width - FIRST) / 2, sea_row - 40), (FIRST + 1, WORDMARK.width(), 8, sea_row - 24)]
    } else {
        [(0, WORDMARK.width(), (width - WORDMARK.width()) / 2, sea_row - 17), (0, 0, 0, 0)]
    };
    for (first, end, x, y) in parts {
        for (column, row) in WORDMARK.dots().filter(|(column, _)| (*first..*end).contains(column)) {
            let x = x + column - first;
            if x < seen {
                canvas.dot(x, y + row, Ink::Dark);
            }
        }
    }
    leap.draw(canvas, age, age, None, 0);
}

/// Takes the picture away: to a line, to a dot, and to nothing.
pub(crate) fn close(canvas: &mut Canvas<'_>, age: u32) {
    let (width, height) = (canvas.width(), canvas.height());
    let step = (age / STEP) as i32;
    let open = match step {
        0..3 => height * (3 - step) / 4,
        _ => 2,
    };
    let across = match step {
        0..3 => width,
        3 => width * 2 / 3,
        4 => 6,
        _ => 0,
    };
    let left = canvas.area().center(across, open);
    canvas.fill(Area::new(0, 0, width, left.y), Ink::Clear);
    canvas.fill(Area::new(0, left.bottom(), width, height - left.bottom()), Ink::Clear);
    canvas.fill(Area::new(0, left.y, left.x, open), Ink::Clear);
    canvas.fill(Area::new(left.right(), left.y, width - left.right(), open), Ink::Clear);
    canvas.fill(Area { height: 1, ..left }, Ink::Dark);
    canvas.fill(Area { y: left.bottom() - 1, height: 1, ..left }, Ink::Dark);
}

/// How much of a way around there is, whatever its length.
const WHOLE: i32 = 1024;

/// The dolphin of the brand goes around its circle once, from the tail to the nose.
pub(crate) fn draw_mark(canvas: &mut Canvas<'_>, x: i32, y: i32, age: u32) {
    const STEPS: i32 = 5;
    let seen = 1 + (age / STEP).min(STEPS as u32) as i32;
    for (column, row) in MARK.dots() {
        if seen > STEPS || way_around(column - MARK.width() / 2, row - MARK.height() / 2) * (STEPS + 1) < seen * WHOLE {
            canvas.dot(x + column, y + row, Ink::Dark);
        }
    }
}

/// How far around the circle this is, clockwise from the bottom, from 0 to [`WHOLE`]. It goes along a square standing
/// on its corner, which is near enough and needs no table.
fn way_around(x: i32, y: i32) -> i32 {
    const SIDE: i32 = WHOLE / 4;
    let far = x.abs() + y.abs();
    if far == 0 {
        return 0;
    }
    match (x < 0, y > 0) {
        (true, true) => SIDE * -x / far,
        (true, false) => SIDE + SIDE * -y / far,
        (false, false) => 2 * SIDE + SIDE * x / far,
        (false, true) => 3 * SIDE + SIDE * y / far,
    }
}

/// A fin goes along the water in the lowest row, and under at its end. It says that something goes on, and not how far
/// it is.
pub(crate) fn swim(canvas: &mut Canvas<'_>, age: u32) {
    const PACE: i32 = 5;
    let (width, water) = (canvas.width(), canvas.height() - 2);
    let step = (age / STEP) as i32;
    let way = width + 2 * FIN.width();
    let x = step * PACE % way - FIN.width() / 2;
    // It comes up at one end, and goes down at the other.
    let to_end = x.min(width - FIN.width() - x);
    let under = (4 - to_end).clamp(0, FIN.height());
    let over = Area { height: water, ..canvas.area() };
    canvas.part(over).draw(&FIN, x, water - FIN.height() + under);
    for column in 0..width {
        // The water is open where the fin has just been, and closes around it.
        let behind = x - column;
        if !(1..=9).contains(&behind) || behind % 4 == 0 {
            let is_at_fin = (1 - FIN.width()..=0).contains(&behind);
            canvas.dot(column, water + if is_at_fin { 0 } else { ripple(column + step) }, Ink::Dark);
        }
    }
}

/// A job with a known end, as the way of a small dolphin over the sea. What is behind it is done.
pub(crate) fn travel(canvas: &mut Canvas<'_>, percent: u8, age: u32) {
    /// How long a leap takes, and how long it is until the next one, in milliseconds.
    const LEAP: u32 = 1_000;
    const EACH: u32 = 1_500;
    const DEPTH: i32 = 6;
    let (width, sea_row) = (canvas.width(), canvas.height() - DEPTH);
    let done = width * i32::from(percent.min(100)) / 100;
    // It goes forward by itself as well, so that it leaps from behind its place to over it.
    let reach = (width / 6).min(20);
    let from = done.clamp(reach, width - reach) - reach;
    let leap = Leap {
        size: 22.0,
        deep: 11.0,
        from: from as f32,
        to: (from + 2 * reach) as f32,
        sea: sea_row,
        height: (sea_row - 9).clamp(4, 18) as f32,
        long: LEAP,
        hits: [1, 1],
    };
    leap.draw(canvas, age, age % EACH, Some(EACH), done);
    canvas.fill(Area::new(0, sea_row + DEPTH - 1, width, 1), Ink::Dark);
}
