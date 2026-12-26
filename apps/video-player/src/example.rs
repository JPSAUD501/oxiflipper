// SPDX-License-Identifier: GPL-3.0-only

//! A video for the pictures of the screens. The files of a scene are text, so no byte here is over 127: the dots are
//! those of a wall of lamps, with a gap where the last bit of each byte would be.

const FRAMES: usize = 40;
const WIDTH: usize = 120;
const HEIGHT: usize = 64;
const CHUNK: usize = 102;
const RATE: usize = 1024;
const PICTURE: usize = WIDTH * HEIGHT / 8;
const HEAD: usize = 18;
const LENGTH: usize = HEAD + FRAMES * (PICTURE + CHUNK);

static BYTES: [u8; LENGTH] = ball();

/// Four seconds of a ball that jumps.
pub const BALL: &str = match str::from_utf8(&BYTES) {
    Ok(text) => text,
    Err(_) => panic!("a byte is over 127"),
};

const fn ball() -> [u8; LENGTH] {
    let mut bytes = [0x7F; LENGTH];
    let head = *b"BND!VID\x01";
    let mut at = 0;
    while at < HEAD {
        bytes[at] = match at {
            0..8 => head[at],
            8 => FRAMES as u8,
            12 => CHUNK as u8,
            15 => (RATE >> 8) as u8,
            16 => HEIGHT as u8,
            17 => WIDTH as u8,
            _ => 0,
        };
        at += 1;
    }
    let mut frame = 0;
    while frame < FRAMES {
        let start = HEAD + frame * (PICTURE + CHUNK);
        // The ball goes from side to side, and up and down between the floor and a lamp from the top.
        let (across, jump) = (frame % 24, frame % 10);
        let x = 2 + if across < 12 { across } else { 23 - across };
        let height = if jump < 5 { jump } else { 9 - jump };
        let y = 5 - height;
        let mut at = 0;
        while at < PICTURE {
            let (column, row) = (at % (WIDTH / 8), at / (WIDTH / 8));
            let lamp = row / 8;
            let near = column.abs_diff(x) + lamp.abs_diff(y);
            let is_lit = near <= 1 || lamp == 7;
            bytes[start + at] = if is_lit && row % 8 < 7 {
                0x7F
            } else if row % 8 == 3 {
                // Lamps that are off.
                0x08
            } else {
                0
            };
            at += 1;
        }
        frame += 1;
    }
    bytes
}
