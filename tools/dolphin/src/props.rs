// SPDX-License-Identifier: GPL-3.0-only

//! What is around the dolphin: the sea and the sky, and the things that it plays with. In the drawings `#` is dark, `o` is
//! light and hides what is behind it, and `.` is nothing.

use crate::picture::{Ink, Picture, Point, distance};

pub type Thing = &'static [&'static str];

pub const BALL: [Thing; 4] = [
    &[
        "...#####...",
        "..#ooo###..",
        ".#oooo####.",
        "#ooooo#####",
        "#ooooo#####",
        "#oooo#oooo#",
        "#####ooooo#",
        "#####ooooo#",
        ".####oooo#.",
        "..###ooo#..",
        "...#####...",
    ],
    &[
        "...#####...",
        "..##ooo##..",
        ".##ooooo##.",
        "####ooo####",
        "#####o#####",
        "#ooo###ooo#",
        "#oooo#oooo#",
        "#oooo#oooo#",
        ".#oo###oo#.",
        "..#o###o#..",
        "...#####...",
    ],
    &[
        "...#####...",
        "..###ooo#..",
        ".####oooo#.",
        "#####ooooo#",
        "#####ooooo#",
        "#oooo#oooo#",
        "#ooooo#####",
        "#ooooo#####",
        ".#oooo####.",
        "..#ooo###..",
        "...#####...",
    ],
    &[
        "...#####...",
        "..#o###o#..",
        ".#oo###oo#.",
        "#oooo#oooo#",
        "#oooo#oooo#",
        "#ooo###ooo#",
        "#####o#####",
        "####ooo####",
        ".##ooooo##.",
        "..##ooo##..",
        "...#####...",
    ],
];

/// It swims to the left, and its tail goes to and fro.
pub const FISH: [Thing; 2] = [
    &[
        ".....#####.......",
        "...##oo##o##...##",
        "..#oooo##ooo#.#o#",
        ".#ooooo##oooo##o#",
        "#oo##oo##ooooo#o#",
        "#oo##oo##oooooo#.",
        "#oooooo##ooooo#o#",
        ".##oooo##oooo##o#",
        "..#oooo##ooo#.#o#",
        "...##oo##o##...##",
        ".....#####.......",
    ],
    &[
        ".....#####.......",
        "...##oo##o##.....",
        "..#oooo##ooo#.##.",
        ".#ooooo##oooo##o#",
        "#oo##oo##oooooo#.",
        "#oo##oo##oooooo#.",
        "#oooooo##oooooo#.",
        ".##oooo##oooo##o#",
        "..#oooo##ooo#.##.",
        "...##oo##o##.....",
        ".....#####.......",
    ],
];

/// The same one, when it is afraid.
pub const PUFFED: Thing = &[
    "......#...#......",
    "..#...#...#...#..",
    "...#.#######.#...",
    "....##ooooo##....",
    "...#ooooooooo#...",
    ".##ooooooooooo##.",
    "..#o##oooooooo#.#",
    "..#o##oooooooo###",
    "###ooooooooooo#o#",
    "..#ooooooooooo###",
    "..#o##oooooooo#.#",
    ".##ooooooooooo##.",
    "...#ooooooooo#...",
    "....##ooooo##....",
    "...#.#######.#...",
    "..#...#...#...#..",
    "......#...#......",
];

/// It lies in the water with its neck to the left, first with a letter and a cork in it, and then without them.
pub const BOTTLES: [Thing; 2] = [
    &[
        ".........###########.",
        "......###ooooooooooo#",
        "##.###ooo#########oo#",
        "####ooooo#ooo#ooo#oo#",
        "####ooooo#oo#o#oo#oo#",
        "##.###ooo#########oo#",
        "......###ooooooooooo#",
        ".........###########.",
    ],
    &[
        ".........###########.",
        "......###ooooooooooo#",
        "...###oooooooooooooo#",
        "...#oooooooooooooooo#",
        "...#ooooooooooooo#oo#",
        "...###ooooooooooo#oo#",
        "......###ooooooooooo#",
        ".........###########.",
    ],
];

/// What the letter says.
pub const LETTER: Thing = &[
    "##################",
    "#oooooooooooooooo#",
    "#ooo###oooo###ooo#",
    "#oo#####oo#####oo#",
    "#oo############oo#",
    "#oo############oo#",
    "#ooo##########ooo#",
    "#oooo########oooo#",
    "#ooooo######ooooo#",
    "#oooooo####oooooo#",
    "#ooooooo##ooooooo#",
    "#oooooooooooooooo#",
    "##################",
];
pub const FOLDED_LETTER: Thing = &["#########", "#ooooooo#", "#o##o##o#", "#ooooooo#", "#########"];

pub const NOTE: Thing = &["....#", "....##", "....#.#", "....#.#", "....#", ".####", "#####", "#####", ".###."];
pub const NOTES: Thing =
    &["...######", "...######", "...#....#", "...#....#", "...#....#", ".###..###", "####.####", ".##...##."];

pub const CLOUD: Thing = &[
    "..........######..............",
    ".......###oooooo##............",
    "......#oooooooooo#..####......",
    ".....#oooooooooooo##oooo##....",
    "..####ooooooooooooooooooo#....",
    ".#oooooooooooooooooooooooo###.",
    "#oooooooooooooooooooooooooooo#",
    "#oooooooooooooooooooooooooooo#",
    "#ooooooooooooooooooooooooooo#.",
    ".###########################..",
];

pub const STAR: Thing = &[".#.", "###", ".#."];

/// It walks to the side, on one half of its legs and then on the other.
pub const CRAB: [Thing; 2] = [
    &[
        "##.............##",
        "#.#..#.....#..#.#",
        "####.#.....#.####",
        ".##..#.....#..##.",
        "..#.#########.#..",
        "..###ooooooo###..",
        "...#ooooooooo#...",
        ".###ooooooooo###.",
        "#..#ooooooooo#..#",
        "..#.#########.#..",
        ".#...#.....#...#.",
    ],
    &[
        "#.#...........#.#",
        "#.#..#.....#..#.#",
        "####.#.....#.####",
        ".##..#.....#..##.",
        "..#.#########.#..",
        "..###ooooooo###..",
        "...#ooooooooo#...",
        "..##ooooooooo##..",
        ".#.#ooooooooo#.#.",
        ".#..#########..#.",
        "...#..#...#..#...",
    ],
];

/// A closed chest, and one with its lid up.
pub const CHEST: Thing = &[
    "..####################..",
    ".#oooooooooooooooooooo#.",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "########################",
    "#oooooooo##oo##oooooooo#",
    "########################",
    "#oooooooo##oo##oooooooo#",
    "#ooooooooo####ooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "########################",
];
/// The lid is its first five rows. What is between that and the rest is dark.
pub const OPEN_CHEST: Thing = &[
    "..####################..",
    ".#oooooooooooooooooooo#.",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "########################",
    "########################",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "#oooooooooooooooooooooo#",
    "########################",
];

/// The head of an octopus, which hides in the chest.
pub const OCTOPUS: Thing = &[
    "....######....",
    "..##oooooo##..",
    ".#oooooooooo#.",
    "#oooooooooooo#",
    "#oo##oooo##oo#",
    "#oo##oooo##oo#",
    "#oooooooooooo#",
    "#ooooo##ooooo#",
    "#oooooooooooo#",
];
/// It is light, because it is in the dark of the chest.
pub const ARMS: [Thing; 2] = [
    &[".oo.", ".ooo", "..oo", "..oo", "..oo", ".oo.", "oo..", "oo.."],
    &["....", "....", "....", "..oo", ".ooo", ".oo.", "oo..", "oo.."],
];

pub fn put(on: &mut Picture, thing: Thing, x: i32, y: i32) {
    for (row, line) in (y..).zip(thing) {
        for (column, letter) in (x..).zip(line.bytes()) {
            match letter {
                b'#' => on.dot(column, row, Ink::Dark),
                b'o' => on.dot(column, row, Ink::Light),
                _ => {}
            }
        }
    }
}

/// The same waves as at the start of the device: see `sea` in crates/design.
const WAVES: [i32; 12] = [0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1];

/// How far under its row the surface is in this column.
pub fn wave(x: i32, step: i32) -> i32 {
    WAVES[(x + step).rem_euclid(WAVES.len() as i32) as usize]
}

/// The surface of the water, with less and less of it below. It goes one dot to the left with each step.
pub fn sea(on: &mut Picture, y: i32, step: i32, ink: Ink) {
    for x in 0..on.width {
        on.dot(x, y + wave(x, step), ink);
        for (under, most, apart) in [(5, 5, 14), (8, 3, 22)] {
            if (x + step / 2 + 3 * under).rem_euclid(apart) < most {
                on.dot(x, y + under, ink);
            }
        }
    }
}

/// Drops that fly up from where something goes through the water, at three moments.
pub fn splash(on: &mut Picture, x: i32, sea: i32, step: i32, ink: Ink) {
    const DROPS: [&[(i32, i32)]; 4] = [
        &[(3, 2), (5, 1), (7, 2)],
        &[(2, 7), (5, 5), (8, 6), (10, 3)],
        &[(3, 10), (7, 8), (11, 7), (13, 3)],
        &[(6, 4), (12, 3), (15, 1)],
    ];
    let Some(drops) = usize::try_from(step).ok().and_then(|step| DROPS.get(step)) else { return };
    for (aside, up) in *drops {
        for x in [x - aside, x + aside] {
            on.fill(x, sea - up - 1, 1 + aside % 2, 1 + up / 6, ink);
        }
    }
}

/// A bubble, with a spark on it when it is large enough. It hides what is behind.
pub fn bubble(on: &mut Picture, (x, y): Point, radius: f32) {
    if radius < 1.0 {
        return on.dot(x as i32, y as i32, Ink::Dark);
    }
    on.disc((x, y), radius, Ink::Light);
    on.ring((x, y), radius);
    if radius >= 3.0 {
        on.dot((x - radius * 0.45) as i32, (y - radius * 0.45) as i32, Ink::Dark);
    }
}

/// What is left of a bubble in the moment that it is gone.
pub fn pop(on: &mut Picture, (x, y): Point, radius: f32) {
    for turn in 0..8 {
        let (sin, cos) = (turn as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let far = |far: f32| (x + cos * (radius + far), y + sin * (radius + far));
        on.line(far(0.0), far(1.5), 1.0, Ink::Dark);
    }
}

/// The bottom of the sea, with sand and two plants that lean to and fro with the steps.
pub fn ground(on: &mut Picture, y: i32, lean: i32, plants: &[(i32, i32)]) {
    for x in 0..on.width {
        on.dot(x, y + i32::from((x * 7 / 16) % 9 < 3), Ink::Dark);
        if (x * 5) % 13 == 1 {
            on.dot(x, y + 3 + x % 3, Ink::Dark);
        }
    }
    for (x, tall) in plants {
        for (blade, tall) in [(-4, tall - 3), (0, tall + 3), (4, tall - 5)] {
            for up in 0..tall {
                let sway = ((up as f32 * 0.5).sin() * 1.3 + (lean * up) as f32 / 12.0).round() as i32;
                on.dot(x + blade + sway, y - up, Ink::Dark);
                if up < tall * 2 / 3 {
                    on.dot(x + blade + sway + 1, y - up, Ink::Dark);
                }
            }
        }
    }
}

/// Folded out of paper. Its middle is this many dots right of its place.
pub const BOAT_MIDDLE: i32 = 15;

pub fn boat(on: &mut Picture, x: i32, y: i32) {
    let at = |(across, down): (i32, i32)| ((x + across) as f32, (y + down) as f32);
    let sail = [(7, 10), (15, 0), (23, 10)].map(at);
    let hull = [(0, 6), (7, 10), (23, 10), (30, 6), (24, 16), (6, 16), (0, 6)].map(at);
    on.polygon(&sail, Ink::Light);
    on.lines(&sail, 1.0, Ink::Dark);
    on.line(sail[1], at((15, 10)), 1.0, Ink::Dark);
    on.polygon(&hull, Ink::Light);
    on.lines(&hull, 1.0, Ink::Dark);
}

/// A moon with a face of shade on one side. `full` goes from a thin one, with 0, to a whole one, with 1.
pub fn moon(on: &mut Picture, middle: Point, radius: f32, full: f32, ink: Ink) {
    let shade = (middle.0 - radius * (0.45 + 1.6 * full), middle.1 - radius * 0.25);
    on.shape(ink, |place| distance(place, middle) <= radius && distance(place, shade) > radius * 0.95);
}

/// Letters of one that sleeps, on their way up. Each is there for a part of the way.
pub fn zs(on: &mut Picture, (x, y): (i32, i32), step: i32, ink: Ink) {
    const SMALL: Thing = &["###", "..#", ".#.", "###"];
    const LARGE: Thing = &["#####", "...#.", "..#..", ".#...", "#####"];
    for (from, thing, aside, up) in [(0, SMALL, 0, 0), (1, SMALL, 5, 7), (2, LARGE, 9, 15)] {
        if (from..from + 3).contains(&step) {
            for (row, line) in (y - up..).zip(thing) {
                for (column, _) in (x + aside..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
                    on.dot(column, row, ink);
                }
            }
        }
    }
}
