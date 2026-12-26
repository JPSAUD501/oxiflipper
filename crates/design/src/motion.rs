// SPDX-License-Identifier: GPL-3.0-only

//! What moves, and how. The display takes a moment to change a dot, so everything goes in few and large steps. None of
//! it keeps a key waiting: whatever is on its way when a key goes down gives way to what the key does.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::Ink,
};

/// How long one step of anything that moves takes, in milliseconds. The shell draws the picture again as often.
pub(crate) const STEP: u32 = 80;

/// The dolphin on its way up, over the top and down again.
#[rustfmt::skip]
const SMALL: [Drawing<'static>; 5] = [
    drawing!(
        "..............###"
        ".........######.."
        ".......#######..."
        "...##########...."
        "..###########...."
        ".....#######....."
        "....########....."
        "....########....."
        "....#####..#....."
        "....####........."
        "...####.........."
        "...###..........."
        "...##............"
        "...##............"
        "...#............."
        "..##............."
        "####............."
        "#####............"
        "...##............"
        "....#............"
        "....#............"
    ),
    drawing!(
        ".......#####..........."
        ".........#########....."
        "..........#############"
        "........############..."
        "........##########....."
        ".......#########......."
        "......#########........"
        "......####....#........"
        ".....###......#........"
        "....##................."
        ".####.................."
        "#####.................."
        "..##..................."
        "..##..................."
        "..##..................."
        "..#...................."
    ),
    drawing!(
        "............##..........."
        "............###.........."
        ".............###........."
        "...........#######......."
        ".........###########....."
        ".......##############...."
        "......################..."
        ".#######.###############."
        ".####.........##.......##"
        ".###..........##........."
        ".##......................"
        ".#......................."
        "#........................"
    ),
    drawing!(
        "..............#......."
        ".#............##......"
        ".###......##..###....."
        ".################....."
        ".####.###########....."
        "##.......##########..."
        "...........########..."
        "............########.."
        ".............#######.."
        "............###.####.."
        "..................###."
        "....................##"
        ".....................#"
    ),
    drawing!(
        "...#.............."
        "..##.............."
        "..###............."
        "######............"
        "########.......#.."
        "......#####....#.."
        ".......######..##."
        "........#########."
        ".........########."
        "..........######.."
        "..........#######."
        "...........######."
        "..........#######."
        "..........#######."
        ".............####."
        "..............###."
        "...............##."
        "................#."
        "................##"
        "................##"
    ),
];

const FIN: Drawing<'static> = drawing!(
    "##......"
    ".###...."
    ".#####.."
    ".######."
    "########"
);

/// One wave of the sea, from its top.
const WAVES: [i32; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];

/// The same on calm water.
pub(crate) fn ripple(at: i32) -> i32 {
    WAVES[at.rem_euclid(WAVES.len() as i32) as usize] / 2
}

/// How high the drops of a splash fly, one row for each of its steps.
const DROPS: [&[(i32, i32)]; 3] = [&[(3, 3), (5, 1)], &[(0, 5), (4, 6), (7, 3)], &[(5, 4), (9, 2)]];

/// One leap out of the water.
struct Leap<'a> {
    dolphin: &'a [Drawing<'static>; 5],
    from: i32,
    to: i32,
    /// The row of the water.
    sea: i32,
    /// How far over the water its middle gets.
    height: i32,
}

/// How much of a leap there is, whatever its length.
const WHOLE: i32 = 1024;

impl Leap<'_> {
    /// How far under the water its middle is when nothing of it can be seen.
    const DEEP: i32 = 14;

    /// Where its middle is, `at` from 0 to [`WHOLE`].
    fn middle(&self, at: i32) -> (i32, i32) {
        let rise = self.height + Self::DEEP;
        let x = self.from + (self.to - self.from) * at / WHOLE;
        (x, self.sea + Self::DEEP - rise * (4 * at * (WHOLE - at) / WHOLE) / WHOLE)
    }

    fn draw(&self, canvas: &mut Canvas<'_>, at: i32) {
        if at >= WHOLE {
            return;
        }
        let rise = 4 * (self.height + Self::DEEP) * (WHOLE - 2 * at) / WHOLE;
        let steep = 100 * rise / (self.to - self.from).max(1);
        // Halfway between the angles that there are: 25 and 50 degrees.
        let pose = match steep {
            75.. => 0,
            21.. => 1,
            -20.. => 2,
            -74.. => 3,
            _ => 4,
        };
        let dolphin = &self.dolphin[pose];
        let (x, y) = self.middle(at);
        let over = Area { height: self.sea, ..canvas.area() };
        canvas.part(over).draw(dolphin, x - dolphin.width() / 2, y - dolphin.height() / 2);
    }

    /// Where it goes through the water, and how long before the end of the leap that is.
    fn crossing(&self) -> i32 {
        // The part of the way that is under the water, by its half: near enough for a few drops.
        WHOLE * Self::DEEP / (self.height + Self::DEEP) / 4
    }
}

fn splash(canvas: &mut Canvas<'_>, x: i32, sea: i32, step: i32) {
    for (aside, up) in usize::try_from(step).ok().and_then(|step| DROPS.get(step)).into_iter().copied().flatten() {
        for x in [x - aside, x + aside] {
            canvas.fill(Area::new(x, sea - up - 1, 1 + i32::from(up % 2 == 0), 1), Ink::Dark);
        }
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
        // The water is open where the fin has just been.
        let behind = x - column;
        if !(1..=9).contains(&behind) || behind % 4 == 0 {
            canvas.dot(column, water + ripple(column + step), Ink::Dark);
        }
    }
}

/// A job with a known end, as the way of a small dolphin over the sea. What is behind it is done.
pub(crate) fn travel(canvas: &mut Canvas<'_>, percent: u8, age: u32) {
    /// How many steps a leap takes, and how many it is under the water until the next one.
    const LEAP: u32 = 11;
    const UNDER: u32 = 6;
    const DEPTH: i32 = 6;
    let (width, sea_row) = (canvas.width(), canvas.height() - DEPTH);
    let done = width * i32::from(percent.min(100)) / 100;
    let step = age / STEP;
    // It goes forward by itself as well, so that it leaps from behind its place to over it.
    let reach = (width / 6).min(20);
    let from = done.clamp(reach, width - reach) - reach;
    let height = (sea_row - 9).clamp(4, 18);
    let leap = Leap { dolphin: &SMALL, from, to: from + 2 * reach, sea: sea_row, height };
    let turn = step % (LEAP + UNDER);
    if turn < LEAP {
        leap.draw(canvas, (turn * WHOLE as u32 / (LEAP - 1)) as i32);
    }
    let out = LEAP - 1 - (leap.crossing() as u32 * LEAP / WHOLE as u32);
    splash(canvas, leap.to - reach * leap.crossing() / WHOLE, sea_row, turn as i32 - out as i32);
    for column in 0..width {
        let wave = ripple(column + step as i32);
        canvas.dot(column, sea_row + wave, Ink::Dark);
        if column < done {
            canvas.fill(Area::new(column, sea_row + wave, 1, DEPTH - wave), Ink::Dark);
        }
    }
    canvas.fill(Area::new(0, sea_row + DEPTH - 1, width, 1), Ink::Dark);
}
