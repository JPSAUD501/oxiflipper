// SPDX-License-Identifier: GPL-3.0-only

//! Our own pictures, drawn here because a card of a scene has text in its files. So every byte is one that a text can
//! have, which leaves the first dot of each byte of a `.bm` clear.

use oxiflipper_design::Key;
use oxiflipper_kit::{Card, Scene, Step};

const OPEN: Step = Step::Press(Key::Ok);

const BOAT: [&[u8; 16]; 8] = [
    b"................",
    b".......#........",
    b".......##.......",
    b".......###......",
    b".......####.....",
    b".#############..",
    b"..###########...",
    b"################",
];

const BOAT_FILE: [u8; 1025] = {
    let mut file = [0; 1025];
    let mut at = 0;
    while at < 1024 {
        let (row, column) = (at / 16, at % 16);
        if BOAT[row / 8][column] == b'#' && row % 8 != 0 {
            file[at + 1] = 0x7f;
        }
        at += 1;
    }
    file
};

const WIDTH: i32 = 256;
const HEIGHT: i32 = 112;
const START: usize = 14 + 40 + 4 * 4;
const LONG: usize = START + (WIDTH * HEIGHT / 2) as usize;

/// A lighthouse at night. The colors are black, almost white, dark gray and gray.
const fn color(x: i32, y: i32) -> u8 {
    let (from_tower, from_lamp) = ((x - 56).abs(), (y - 35).abs());
    let (moon, shade) = ((x - 206, y - 22), (x - 196, y - 17));
    if y >= 24 && y < 30 && from_tower <= y - 22 || y >= 30 && y < 40 && from_tower < 6 {
        return 1;
    }
    if y >= 40 && y < 90 && from_tower < 8 + (y - 40) / 8 {
        return if (y - 40) / 10 % 2 == 0 { 1 } else { 0 };
    }
    if y >= 86 && from_tower < 24 + (y - 86) * 2 {
        return 0;
    }
    if y >= 92 {
        return if (x + y * 11) % 46 < 14 && y % 5 == 0 { 1 } else { 2 };
    }
    let is_moon = moon.0 * moon.0 + moon.1 * moon.1 < 225 && shade.0 * shade.0 + shade.1 * shade.1 > 150;
    let is_star = (x * 7 + y * 131) % 1021 < 3 && y % 4 == 0;
    if is_moon || is_star {
        return 1;
    }
    if x > 62 && from_lamp < (x - 62) / 9 { 3 } else { 0 }
}

const NIGHT_FILE: [u8; LONG] = {
    let mut file = [0; LONG];
    let head: [(usize, u8); 14] = [
        (0, b'B'),
        (1, b'M'),
        (10, START as u8),
        (14, 40),
        (19, (WIDTH >> 8) as u8),
        (22, HEIGHT as u8),
        (26, 1),
        (28, 4),
        (46, 4),
        (58, 0xef),
        (59, 0xbf),
        (60, 0xbf),
        (62, 0x30),
        (63, 0x30),
    ];
    let mut at = 0;
    while at < head.len() {
        file[head[at].0] = head[at].1;
        at += 1;
    }
    (file[64], file[66], file[67], file[68]) = (0x30, 0x70, 0x70, 0x70);
    let mut at = START;
    while at < LONG {
        let place = (at - START) as i32;
        // The lowest row comes first, and there are two dots in each byte.
        let color = color(place % (WIDTH / 2) * 2, HEIGHT - 1 - place / (WIDTH / 2));
        file[at] = color << 4 | color;
        at += 1;
    }
    file
};

const fn text(file: &'static [u8]) -> &'static str {
    match str::from_utf8(file) {
        Ok(text) => text,
        Err(_) => "",
    }
}

const CARD: Card = Card::In(&[("/ext/Boat.bm", text(&BOAT_FILE)), ("/ext/Night.bmp", text(&NIGHT_FILE))]);
const NIGHT: Step = Step::Press(Key::Down);

pub const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: CARD, steps: &[] },
    Scene { name: "a picture of the Flipper", card: CARD, steps: &[OPEN] },
    Scene { name: "its menu", card: CARD, steps: &[OPEN, OPEN] },
    Scene { name: "its negative", card: CARD, steps: &[OPEN, OPEN, OPEN, Step::Press(Key::Back)] },
    Scene { name: "a large picture, whole", card: CARD, steps: &[NIGHT, OPEN, Step::Wait(500)] },
    Scene { name: "the menu of a large one", card: CARD, steps: &[NIGHT, OPEN, OPEN, Step::Press(Key::Down)] },
    Scene {
        name: "a part of it, at its size",
        card: CARD,
        steps: &[
            NIGHT,
            OPEN,
            OPEN,
            Step::Press(Key::Down),
            OPEN,
            Step::Press(Key::Back),
            Step::Press(Key::Right),
            Step::Wait(500),
        ],
    },
    Scene { name: "about the file", card: CARD, steps: &[NIGHT, OPEN, OPEN, Step::Press(Key::Up), OPEN] },
    Scene { name: "one that does not open", card: Card::In(&[("/ext/Odd.bm", "GIF89a")]), steps: &[OPEN] },
    Scene { name: "no file open", card: CARD, steps: &[Step::Press(Key::Back)] },
    Scene { name: "no pictures", card: Card::In(&[]), steps: &[] },
    Scene { name: "the card pulled out", card: CARD, steps: &[Step::PullCard, OPEN] },
];
