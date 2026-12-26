// SPDX-License-Identifier: GPL-3.0-only

//! What is beside the dolphin: the thing that is wrong, what is in the sky, and what rises from the water.

use oxiflipper_design::{
    Area, Canvas, Drawing, Ink,
    dolphin::{
        sine,
        water::{nearest, turns},
    },
    drawing,
};

/// What swims beside it, because it is wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Thing {
    /// The place of a card, without one.
    NoCard,
    BadCard,
    WornBattery,
    /// The folder is open, and nothing is in it.
    NoFiles,
}

impl Thing {
    pub const fn drawing(self, clock: u32) -> &'static Drawing<'static> {
        match self {
            Self::NoCard => &PLACE_OF_CARD,
            Self::BadCard => &BAD_CARD,
            // The last bit of charge comes and goes.
            Self::WornBattery if clock % 2_000 < 1_300 => &WORN_BATTERY,
            Self::WornBattery => &EMPTY_BATTERY,
            Self::NoFiles => &EMPTY_FOLDER,
        }
    }
}

/// Nothing is behind it, because it is whole and not only its lines.
pub fn put(canvas: &mut Canvas<'_>, thing: &Drawing<'_>, x: i32, y: i32) {
    canvas.fill(Area::new(x, y, thing.width(), thing.height()), Ink::Clear);
    canvas.draw(thing, x, y);
}

/// The part of the day, as the person sees it out of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Hour {
    Morning,
    #[default]
    Day,
    Evening,
    Night,
}

impl Hour {
    /// By the clock of the person, in seconds. Nobody set it when it is 0, and then it is day.
    pub const fn of(clock: u64) -> Self {
        match clock / 3600 % 24 {
            _ if clock == 0 => Self::Day,
            5..9 => Self::Morning,
            9..18 => Self::Day,
            18..22 => Self::Evening,
            _ => Self::Night,
        }
    }

    /// `sky` is what is free over the water, whose surface is its lower edge.
    pub fn draw(self, canvas: &mut Canvas<'_>, sky: Area, clock: u32) {
        match self {
            Self::Day => {}
            Self::Morning | Self::Evening => sun(canvas, sky, self == Self::Evening),
            Self::Night => night(canvas, sky, clock),
        }
    }
}

/// Half of it is behind the sea, and all of it is in the sky of an upright display, whose dolphin has the whole sea. In the
/// evening it goes down in stripes, and in the morning it has rays.
fn sun(canvas: &mut Canvas<'_>, sky: Area, is_evening: bool) {
    const FAR: i32 = 9;
    let is_whole = canvas.is_portrait();
    let (x, y) = (sky.right() - FAR - 7, if is_whole { sky.y + FAR + 9 } else { sky.bottom() });
    let (lowest, stripes) = if is_whole { (-FAR, [0, -3, -6]) } else { (-5, [2, 4, 5]) };
    for up in lowest..=FAR {
        for aside in -FAR..=FAR {
            let is_in = aside * aside + up * up <= FAR * FAR - 6;
            if is_in && !(is_evening && stripes.contains(&up)) {
                canvas.dot(x + aside, y - up, Ink::Dark);
            }
        }
    }
    if !is_evening {
        for (from, step) in
            [((0, 12), (0, 1)), ((9, 9), (1, 1)), ((-9, 9), (-1, 1)), ((13, 3), (2, 1)), ((-13, 3), (-2, 1))]
        {
            for far in 0..3 {
                let (aside, up) = (from.0 + step.0 * far, from.1 + step.1 * far);
                canvas.dot(x + aside, y - up, Ink::Dark);
                if is_whole {
                    canvas.dot(x + aside, y + up, Ink::Dark);
                }
            }
        }
    }
}

fn night(canvas: &mut Canvas<'_>, sky: Area, clock: u32) {
    canvas.draw(&MOON, sky.x + 8, sky.y + 6);
    for ((x, y), own) in
        [((30, 5), 0), ((4, 24), 900), ((102, 8), 1_700), ((118, 20), 2_600), ((52, 2), 3_300)].into_iter()
    {
        let (x, y) = (sky.x + x, sky.y + y);
        if x >= sky.right() - 1 {
            continue;
        }
        canvas.dot(x, y, Ink::Dark);
        // Now and then one of them shines.
        if (clock + own) % 4_100 < 700 {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                canvas.dot(x + dx, y + dy, Ink::Dark);
            }
        }
    }
}

/// A star falls from the upper left, `part` of the way from 0 to 1.
pub fn star(canvas: &mut Canvas<'_>, sky: Area, part: f32) {
    // Where the sky is wide and low it falls flat, and passes over the dolphin.
    let (long, falls) = if canvas.is_portrait() { (58.0, 0.34) } else { (86.0, 0.13) };
    for back in 0..16 {
        let far = part * (long + 16.0) - back as f32;
        if (0.0..long).contains(&far) && (back < 6 || back % 2 == 0) {
            let (x, y) = (sky.x + 20 + nearest(far), sky.y + 1 + nearest(far * falls));
            canvas.dot(x, y, Ink::Dark);
        }
    }
}

/// Warm air goes up from the water at these places.
pub fn steam(canvas: &mut Canvas<'_>, row: i32, places: &[i32], clock: u32) {
    const LASTS: u32 = 3_600;
    for (place, own) in places.iter().zip(0..) {
        let part = turns(clock.wrapping_add(own * 1_300), LASTS);
        // It grows out of the water, and gets thin at the top.
        let (low, high) = (nearest(26.0 * (part - 0.6).max(0.0)), nearest((26.0 * part).min(20.0)));
        for up in low.min(high)..high {
            if part < 0.75 || up % 3 != 0 {
                let aside = 1.7 * sine(up as f32 / 11.0 + own as f32 * 0.3);
                canvas.dot(place + nearest(aside), row - 3 - up, Ink::Dark);
            }
        }
    }
}

/// Letters go up from its head as it sleeps, one after the other.
pub fn snores(canvas: &mut Canvas<'_>, (x, y): (i32, i32), clock: u32) {
    const LASTS: u32 = 4_800;
    // As high as they go, there is room for the widest of them.
    let x = x.min(canvas.width() - 15);
    for own in 0..3 {
        let part = turns(clock.wrapping_add(own * LASTS / 3), LASTS);
        let letter = if part < 0.45 { &SMALL_Z } else { &LARGE_Z };
        if part < 0.9 {
            let aside = 9.0 * part + 1.5 * sine(part * 1.5);
            canvas.draw(letter, x + nearest(aside), y - nearest(21.0 * part));
        }
    }
}

const SMALL_Z: Drawing<'static> = drawing!("###" "..#" ".#." "###");
const LARGE_Z: Drawing<'static> = drawing!("#####" "...#." "..#.." ".#..." "#####");

#[rustfmt::skip]
const MOON: Drawing<'static> = drawing!(
    "...####...."
    ".####......"
    ".###......."
    "####......."
    "####......."
    "####......."
    "#####......"
    "######....#"
    ".#########."
    "..#######.."
    "....###...."
);
/// It swims where the power comes from.
#[rustfmt::skip]
pub const BUOY: Drawing<'static> = drawing!(
    "....#####...."
    "..##.....##.."
    ".#.....#...#."
    ".#....##...#."
    "#....##.....#"
    "#...#####...#"
    "#.....##....#"
    ".#...##....#."
    ".#...#.....#."
    "..##.....##.."
    "....#####...."
);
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
