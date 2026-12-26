// SPDX-License-Identifier: GPL-3.0-only

//! Digits of seven segments, as large as their place, to be read from across a room.

use oxiflipper_design::{Area, Canvas, Ink};

/// Which segments each digit has: the top, the two on the right from above, the bottom, the two on the left from below,
/// and the one in the middle.
#[rustfmt::skip]
const DIGITS: [u8; 10] = [
    0b011_1111, 0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110,
    0b110_1101, 0b111_1101, 0b000_0111, 0b111_1111, 0b110_1111,
];

/// Writes digits and colons in the middle of this place, no wider than their height allows, and narrower when they are
/// many. It says where they are.
pub fn write(canvas: &mut Canvas<'_>, text: &str, place: Area) -> Area {
    let count = text.bytes().filter(u8::is_ascii_digit).count() as i32;
    let colons = text.len() as i32 - count;
    let thick = (place.height / 8).clamp(2, 5);
    let gaps = thick * (text.len() as i32 - 1).max(0);
    let digit = ((place.width - colons * thick - gaps) / count.max(1)).min(place.height * 3 / 5);
    let width = digit * count + colons * thick + gaps;
    let place = Area { x: place.x + (place.width - width) / 2, width, ..place };
    let mut left = place.x;
    for character in text.bytes() {
        if character.is_ascii_digit() {
            let segments = DIGITS[usize::from(character - b'0')];
            // A 1 has only its right side, and goes in the middle of its place.
            let aside = if character == b'1' { (digit - thick) / 2 } else { 0 };
            write_digit(canvas, segments, Area::new(left - aside, place.y, digit, place.height), thick);
            left += digit + thick;
        } else {
            for y in [place.height / 3, place.height * 2 / 3] {
                canvas.fill(Area::new(left, place.y + y - thick / 2, thick, thick), Ink::Dark);
            }
            left += 2 * thick;
        }
    }
    place
}

/// The segments get shorter towards the inside, so that two of them meet at a corner without running into each other.
fn write_digit(canvas: &mut Canvas<'_>, segments: u8, place: Area, thick: i32) {
    let Area { x, y, width, height } = place;
    let has = |segment: u8| segments & (1 << segment) != 0;
    let half = height / 2;
    for at in 0..thick {
        for (segment, row) in [(0, y + at), (3, y + height - 1 - at)] {
            if has(segment) {
                canvas.fill(Area::new(x + at + 1, row, width - 2 * at - 2, 1), Ink::Dark);
            }
        }
        if has(6) {
            let inset = 2 + (at - thick / 2).abs();
            canvas.fill(Area::new(x + inset, y + half - thick / 2 + at, width - 2 * inset, 1), Ink::Dark);
        }
        // They are cut at the outer corner as the rows are, and by half of that in the middle.
        let length = half - 2 - at - at / 2;
        for (segment, column, top) in [
            (1, x + width - 1 - at, y + at + 1),
            (2, x + width - 1 - at, y + half + 1 + at / 2),
            (4, x + at, y + half + 1 + at / 2),
            (5, x + at, y + at + 1),
        ] {
            if has(segment) {
                canvas.fill(Area::new(column, top, 1, length), Ink::Dark);
            }
        }
    }
}
