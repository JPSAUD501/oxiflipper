// SPDX-License-Identifier: GPL-3.0-only

//! Who and what is drawn dot by dot. In the drawings `#` is dark, `o` is light and hides what is behind it, and `.` is
//! nothing.

use crate::picture::{Ink, Picture, Point};

pub type Thing = &'static [&'static str];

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

pub const NOTE: Thing = &["....#", "....##", "....#.#", "....#.#", "....#", ".####", "#####", "#####", ".###."];

pub const NOTES: Thing =
    &["...######", "...######", "...#....#", "...#....#", "...#....#", ".###..###", "####.####", ".##...##."];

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

/// It stands, and looks to the left.
pub const GULL: Thing = &[
    "....#####......",
    "...#ooooo#.....",
    "..##o##oo#.....",
    "###oo##oo#.....",
    ".###ooooo#.....",
    "...#oooooo####.",
    "...#ooooo######",
    "...#oooooo####.",
    "....#oooooo##..",
    ".....#######...",
    ".......#.#.....",
    "......##.##....",
];

/// It stands and looks to the left, with its wings at its sides, and with one up.
pub const PENGUIN: [Thing; 2] = [
    &[
        "....####...",
        "...######..",
        "..#o##o##..",
        "####oo####.",
        "..#oooo###.",
        ".##oooo####",
        ".##oooo####",
        ".##oooo####",
        ".##oooo###.",
        "..##oo###..",
        "..#######..",
        ".###.###...",
    ],
    &[
        "....####..#",
        "...######.#",
        "..#o##o####",
        "####oo####.",
        "..#oooo###.",
        ".##oooo##..",
        ".##oooo##..",
        ".##oooo##..",
        ".##oooo##..",
        "..##oo##...",
        "..#######..",
        ".###.###...",
    ],
];

pub const BOOT: Thing = &[
    "########.....",
    "#oooooo#.....",
    "########.....",
    ".#oooo#......",
    ".#ooo##......",
    ".#oooo#......",
    ".#ooo##......",
    ".#oooo####...",
    "##ooooooo###.",
    "#ooooooooooo#",
    "#############",
    "###..########",
];

pub fn put(on: &mut Picture, thing: Thing, place: Point) {
    draw(on, thing, place, false);
}

/// The other way round, for one that goes to the right.
pub fn put_mirrored(on: &mut Picture, thing: Thing, place: Point) {
    draw(on, thing, place, true);
}

fn draw(on: &mut Picture, thing: Thing, (x, y): Point, is_mirrored: bool) {
    let (x, y) = (x.round() as i32, y.round() as i32);
    let last = thing.iter().map(|line| line.len()).max().unwrap_or(1) as i32 - 1;
    for (row, line) in (y..).zip(thing) {
        for (column, letter) in (0..).zip(line.bytes()) {
            let column = x + if is_mirrored { last - column } else { column };
            match letter {
                b'#' => on.dot(column, row, Ink::Dark),
                b'o' => on.dot(column, row, Ink::Light),
                _ => {}
            }
        }
    }
}
