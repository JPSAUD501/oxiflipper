// SPDX-License-Identifier: GPL-3.0-only

//! What moves, and how. The display takes a moment to change a dot, so what moves is large or stays on each dot for a
//! while. None of it keeps a key waiting: whatever is on its way when a key goes down gives way to what the key does.

use crate::{
    Drawing,
    canvas::{Area, Canvas, Motion},
    dolphin::{leap::Leap, water::Sea},
    drawing,
    frame::Ink,
};

/// How long one picture of what moves is there, in milliseconds.
///
/// Assumed: nobody measured yet how fast this display follows.
pub const FRAME: u32 = 33;
/// The same for what goes on slowly, or with less motion.
pub const STEP: u32 = 80;

/// Notes that this moves, and gives its age: in large steps where the person wants less motion.
pub(crate) fn moving(canvas: &mut Canvas<'_>, age: u32) -> u32 {
    let (every, age) = match canvas.frame.moment.motion {
        Motion::Full => (FRAME, age),
        Motion::Less => (STEP, age / STEP * STEP),
    };
    canvas.moves(every);
    age
}

const FIN: Drawing<'static> = drawing!(
    "##......"
    ".###...."
    ".#####.."
    ".######."
    "########"
);

/// One wave of the sea, from its top.
pub(crate) const WAVES: [i32; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];

/// The same on calm water.
pub(crate) fn ripple(at: i32) -> i32 {
    WAVES[at.rem_euclid(WAVES.len() as i32) as usize] / 2
}

/// A fin goes along the water in the lowest row, and under at its end. It says that something goes on, and not how far
/// it is.
pub(crate) fn swim(canvas: &mut Canvas<'_>, age: u32) {
    const PACE: i32 = 5;
    let (width, water) = (canvas.width(), canvas.height() - 2);
    let age = moving(canvas, age);
    let step = (age / STEP) as i32;
    let way = width + 2 * FIN.width();
    let x = (age * PACE as u32 / STEP) as i32 % way - FIN.width() / 2;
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
    let age = moving(canvas, age);
    let done = width * i32::from(percent.min(100)) / 100;
    // It goes forward by itself as well, so that it leaps from behind its place to over it.
    let reach = (width / 6).min(20);
    let from = done.clamp(reach, width - reach) - reach;
    let round = age / EACH;
    let leap = Leap {
        from: from as f32,
        to: (from + 2 * reach) as f32,
        row: sea_row,
        height: (sea_row - 9).clamp(4, 18) as f32,
        size: 22.0,
        at: round * EACH,
        takes: LEAP,
        hits: [1, 1],
    };
    let mut splashes = leap.splashes();
    for splash in splashes.iter_mut().filter(|splash| round > 0 && splash.at > age) {
        // What is left of the leap before this one.
        splash.at -= EACH;
    }
    let dolphin = leap.dolphin(age);
    if let Some(dolphin) = &dolphin {
        dolphin.draw(canvas);
    }
    let sea = Sea { dark_to: done, ..Sea::new(sea_row, age, &splashes) };
    sea.draw_around(canvas, dolphin.as_ref(), 0..width);
    canvas.fill(Area::new(0, sea_row + DEPTH - 1, width, 1), Ink::Dark);
}
