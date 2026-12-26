// SPDX-License-Identifier: GPL-3.0-only

//! What moves, and how. The display takes a moment to change a dot, so what moves is large or stays on each dot for a
//! while. None of it keeps a key waiting: whatever is on its way when a key goes down gives way to what the key does.

use crate::{
    Drawing,
    brand::{MARK, WORDMARK},
    canvas::{Area, Canvas, Motion},
    curve::{WHOLE, mix, part},
    drawing,
    frame::Ink,
};

/// How long there is between two pictures of what moves fast, in milliseconds.
pub(crate) const FRAME: u32 = 33;
/// How long one step of a slow scene takes, in milliseconds.
pub(crate) const STEP: u32 = 80;

/// How long the start takes, in milliseconds.
pub const START: u32 = 19 * STEP;
/// How long the picture takes to close when the device goes off, in milliseconds.
pub const CLOSING: u32 = 6 * STEP;

/// Notes that this moves, and gives its age: in large steps where the person wants less motion.
pub(crate) fn moving(canvas: &mut Canvas<'_>, age: u32) -> u32 {
    let (every, age) = match canvas.moment().motion {
        Motion::Full => (FRAME, age),
        Motion::Less => (STEP, age / STEP * STEP),
    };
    canvas.moves(every);
    age
}

/// The dolphin on its way up, over the top and down again.
#[rustfmt::skip]
const LARGE: [Drawing<'static>; 5] = [
    drawing!(
        "............................##"
        ".........................#####"
        "...................#...#####.."
        "...............###########...."
        "..............###########....."
        ".........#...###########......"
        "......#################......."
        "....###################......."
        "...###################........"
        ".........############........."
        ".........###########.........."
        "........############.........."
        "........#############........."
        ".......##############........."
        ".......#########..###........."
        ".......########....##........."
        "......########......#........."
        "......#######................."
        "......######.................."
        "......#####..................."
        "......####...................."
        "......###....................."
        "......###....................."
        "......##......................"
        "......##......................"
        ".....##......................."
        "....###......................."
        "...####......................."
        "..######......................"
        "########......................"
        "########......................"
        "...#####......................"
        ".....###......................"
        "......##......................"
        "......##......................"
        ".......#......................"
        ".......#......................"
    ),
    drawing!(
        ".............######....................."
        "..............#######...####............"
        "................###############........."
        ".................################......."
        ".................#######################"
        "................########################"
        "...............##################......."
        "..............#################........."
        ".............################..........."
        "............###############............."
        "...........################............."
        "...........###########..###............."
        "..........#########.....##.............."
        "..........#######.......##.............."
        ".........#####..........#..............."
        "........####............#..............."
        "........###............................."
        ".....#####.............................."
        "..#######..............................."
        "#########..............................."
        ".#######................................"
        "...#####................................"
        "....###................................."
        "....###................................."
        "....###................................."
        "....##.................................."
        "....##.................................."
        ".....#.................................."
    ),
    drawing!(
        "...................##......................"
        "....................####..................."
        ".....................####.................."
        ".....................#####................."
        "......................#####................"
        "......................######..............."
        "..................#############............"
        "................#################.........."
        "..............####################........."
        ".............######################........"
        "...........#########################......."
        "#.........###########################......"
        "#######.###############################...."
        ".###########.....########################.."
        ".########................####........#####."
        "..######................####............###"
        "..#####.................###................"
        "..####..................##................."
        "..###...................#.................."
        ".###......................................."
        ".##........................................"
        ".#........................................."
        "#.........................................."
    ),
    drawing!(
        "...........................#............."
        "...........................##............"
        "....##.....................###..........."
        "....###....................####.........."
        ".....####..................####.........."
        ".....#####.....#################........."
        ".....###########################........."
        "....############################........."
        "....######....###################........"
        "..#####..........#################......."
        ".####..............################......"
        "##...................###############....."
        "......................##############....."
        "........................#############...."
        "..........................###########...."
        ".........................############...."
        "........................#####.########..."
        ".......................####.....######..."
        ".......................#..........#####.."
        "....................................####."
        ".....................................###."
        "......................................###"
        ".......................................##"
        "........................................#"
    ),
    drawing!(
        ".......##........................"
        ".......##........................"
        ".......###......................."
        "......#####......................"
        ".....######......................"
        "...#########....................."
        "#############...................."
        "......##########.............#..."
        "............########........##..."
        "..............########......###.."
        "...............#########....###.."
        "................##########..###.."
        ".................##############.."
        ".................##############.."
        "..................#############.."
        "...................###########..."
        "....................##########..."
        "....................###########.."
        ".....................##########.."
        "......................##########."
        ".....................###########."
        "...................#############."
        "..................##############."
        ".........................#######."
        ".........................#######."
        "..........................######."
        "...........................#####."
        "............................####."
        ".............................###."
        "..............................##."
        "..............................##."
        "..............................###"
        "...............................##"
        "...............................##"
    ),
];

/// The same for a sea that is not the whole picture.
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
fn ripple(at: i32) -> i32 {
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

/// The surface of the water, with less and less of it below. It moves one dot to the left at each `step`.
fn sea(canvas: &mut Canvas<'_>, y: i32, step: u32) {
    let step = step as i32;
    for x in 0..canvas.width() {
        let wave = |at: i32| WAVES[at.rem_euclid(WAVES.len() as i32) as usize];
        canvas.dot(x, y + wave(x + step), Ink::Dark);
        for (under, most, apart) in [(5, 5, 14), (8, 3, 22)] {
            if (x + step / 2 + 3 * under).rem_euclid(apart) < most {
                canvas.dot(x, y + under, Ink::Dark);
            }
        }
    }
}

fn splash(canvas: &mut Canvas<'_>, x: i32, sea: i32, step: i32) {
    for (aside, up) in usize::try_from(step).ok().and_then(|step| DROPS.get(step)).into_iter().copied().flatten() {
        for x in [x - aside, x + aside] {
            canvas.fill(Area::new(x, sea - up - 1, 1 + i32::from(up % 2 == 0), 1), Ink::Dark);
        }
    }
}

/// The device starts: the dolphin leaps over the sea, and leaves the name behind it.
pub(crate) fn draw_start(canvas: &mut Canvas<'_>, age: u32) {
    const LEAP: u32 = 12;
    let age = moving(canvas, age);
    let step = age / STEP;
    let portrait = canvas.is_portrait();
    let (width, sea_row) = (canvas.width(), canvas.height() - if portrait { 26 } else { 10 });
    let leap = Leap { dolphin: &LARGE, from: -4, to: width + 4, sea: sea_row, height: if portrait { 50 } else { 38 } };
    let at = part(age, 0, LEAP * STEP);
    let seen = if step >= LEAP { width } else { leap.middle(at).0 - LARGE[2].width() / 2 };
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
    leap.draw(canvas, at);
    sea(canvas, sea_row, step);
    let ends = [leap.crossing(), WHOLE - leap.crossing()];
    for cross in ends {
        let began = (cross as u32 * LEAP).div_ceil(WHOLE as u32);
        splash(canvas, leap.middle(cross).0, sea_row, step as i32 - began as i32);
    }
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

/// The dolphin of the brand goes around its circle once, from the tail to the nose.
pub(crate) fn draw_mark(canvas: &mut Canvas<'_>, x: i32, y: i32) {
    const TAKES: u32 = 400;
    let moment = canvas.moment();
    let is_there = moment.reads_all || moment.motion == Motion::Less || moment.age >= TAKES;
    if is_there {
        return canvas.draw(&MARK, x, y);
    }
    canvas.moves(FRAME);
    let seen = mix(WHOLE / 6, WHOLE, part(moment.age, 0, TAKES));
    for (column, row) in MARK.dots() {
        if way_around(column - MARK.width() / 2, row - MARK.height() / 2) < seen {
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
    let age = moving(canvas, age);
    let step = age / STEP;
    // It goes forward by itself as well, so that it leaps from behind its place to over it.
    let reach = (width / 6).min(20);
    let from = done.clamp(reach, width - reach) - reach;
    let height = (sea_row - 9).clamp(4, 18);
    let leap = Leap { dolphin: &SMALL, from, to: from + 2 * reach, sea: sea_row, height };
    let turn = step % (LEAP + UNDER);
    if turn < LEAP {
        leap.draw(canvas, part(age % ((LEAP + UNDER) * STEP), 0, (LEAP - 1) * STEP));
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
