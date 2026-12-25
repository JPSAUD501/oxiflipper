// SPDX-License-Identifier: GPL-3.0-only

//! Ten ways to draw a code. Momentum has ten fonts, whose licences are not all clear, so these are ours: one set of
//! letters, and what each face makes of it. The file has their number, so there are ten here too.

use oxiflipper_design::{Area, Canvas, Ink};

use crate::config::Groups;

pub const COUNT: u8 = 10;

/// How large a letter is before a face makes it another size.
const WIDTH: i32 = 5;
const HEIGHT: i32 = 7;

#[derive(Clone, Copy)]
enum Face {
    /// Twice the size, with its stairs smoothed.
    Round,
    Blocks,
    Tall,
    Bold,
    /// Only the edge of each letter.
    Outline,
    /// Lamps with a gap between them.
    Lamps,
    Slanted,
    /// Clear letters on dark tiles.
    Tiles,
    /// As small as the words.
    Small,
    /// Tall, with a clear line through it every three.
    Stripes,
}

const FACES: [Face; COUNT as usize] = [
    Face::Round,
    Face::Blocks,
    Face::Tall,
    Face::Bold,
    Face::Outline,
    Face::Lamps,
    Face::Slanted,
    Face::Tiles,
    Face::Small,
    Face::Stripes,
];

/// The digits, and the letters that Steam uses, with the left column in the highest of five bits.
const LETTERS: [(u8, [u8; HEIGHT as usize]); 28] = [
    (b'0', [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    (b'1', [0b00100, 0b01100, 0b10100, 0b00100, 0b00100, 0b00100, 0b11111]),
    (b'2', [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111]),
    (b'3', [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110]),
    (b'4', [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
    (b'5', [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
    (b'6', [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110]),
    (b'7', [0b11111, 0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b01000]),
    (b'8', [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
    (b'9', [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100]),
    (b'B', [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110]),
    (b'C', [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110]),
    (b'D', [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
    (b'F', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000]),
    (b'G', [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111]),
    (b'H', [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    (b'J', [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100]),
    (b'K', [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001]),
    (b'M', [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001]),
    (b'N', [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001]),
    (b'P', [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
    (b'Q', [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101]),
    (b'R', [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001]),
    (b'T', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
    (b'V', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100]),
    (b'W', [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001]),
    (b'X', [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001]),
    (b'Y', [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100]),
];

/// Whether a dot of the small letter is dark. Outside of it none is.
fn seed(rows: &[u8; HEIGHT as usize], x: i32, y: i32) -> bool {
    let row = usize::try_from(y).ok().and_then(|y| rows.get(y));
    (0..WIDTH).contains(&x) && row.is_some_and(|row| row >> (WIDTH - 1 - x) & 1 == 1)
}

/// The same of the letter at twice its size.
fn double(rows: &[u8; HEIGHT as usize], x: i32, y: i32) -> bool {
    seed(rows, x.div_euclid(2), y.div_euclid(2))
}

/// The same with the corners of its stairs taken away or filled, as Scale2x does it.
fn smooth(rows: &[u8; HEIGHT as usize], x: i32, y: i32) -> bool {
    let (column, row) = (x.div_euclid(2), y.div_euclid(2));
    let aside = |x: i32| if x.rem_euclid(2) == 0 { -1 } else { 1 };
    let (near_x, near_y) = (seed(rows, column + aside(x), row), seed(rows, column, row + aside(y)));
    let (far_x, far_y) = (seed(rows, column - aside(x), row), seed(rows, column, row - aside(y)));
    if near_x == near_y && near_x != far_x && near_y != far_y { near_x } else { seed(rows, column, row) }
}

/// Between two groups, one over the other.
const LEAST_GAP: i32 = 2;

impl Face {
    const fn size(self) -> (i32, i32) {
        match self {
            Self::Round | Self::Blocks => (10, 14),
            Self::Tall | Self::Stripes => (10, 21),
            Self::Bold => (11, 14),
            Self::Outline | Self::Tiles => (12, 16),
            Self::Lamps => (9, 13),
            Self::Slanted => (13, 14),
            Self::Small => (WIDTH, HEIGHT),
        }
    }

    const fn row_width(self, count: i32) -> i32 {
        count * (self.size().0 + 1) - 1
    }

    fn is_dark(self, rows: &[u8; HEIGHT as usize], x: i32, y: i32) -> bool {
        match self {
            Self::Round => smooth(rows, x, y),
            Self::Blocks => double(rows, x, y),
            Self::Tall => seed(rows, x / 2, y / 3),
            Self::Bold => double(rows, x, y) || double(rows, x - 1, y),
            Self::Outline => {
                let (x, y) = (x - 1, y - 1);
                let is_beside = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| double(rows, x + dx, y + dy));
                is_beside && !double(rows, x, y)
            }
            Self::Lamps => x % 2 == 0 && y % 2 == 0 && seed(rows, x / 2, y / 2),
            Self::Slanted => smooth(rows, x - (13 - y) / 4, y),
            Self::Tiles => {
                let is_corner = (x == 0 || x == 11) && (y == 0 || y == 15);
                !is_corner && !double(rows, x - 1, y - 1)
            }
            Self::Small => seed(rows, x, y),
            Self::Stripes => y % 3 != 2 && seed(rows, x / 2, y / 3),
        }
    }
}

/// How a code goes in this width.
struct Shape {
    face: Face,
    count: i32,
    parts: i32,
    /// All of it is in one row.
    is_whole: bool,
}

impl Shape {
    fn new(width: i32, code: &str, face: u8, groups: Groups) -> Self {
        let face = FACES[usize::from(face) % FACES.len()];
        let count = code.len() as i32;
        let is_whole = face.row_width(count) <= width;
        let parts = match groups {
            Groups::One if is_whole => 1,
            Groups::One => 2,
            groups => groups as i32,
        };
        Self { face, count, parts, is_whole }
    }
}

/// How high a code is at least.
pub fn height(width: i32, code: &str, face: u8, groups: Groups) -> i32 {
    let Shape { face, parts, is_whole, .. } = Shape::new(width, code, face, groups);
    let (_, height) = face.size();
    if is_whole { height } else { parts * (height + LEAST_GAP) - LEAST_GAP }
}

/// Draws a code in the middle of the area. Where it does not fit in one row, each group has a row of its own.
pub fn draw(canvas: &mut Canvas<'_>, area: Area, code: &str, face: u8, groups: Groups) {
    let Shape { face, count, parts, is_whole } = Shape::new(area.width, code, face, groups);
    let (width, height) = face.size();
    let row_width = |count| face.row_width(count);
    let of_part = (count + parts - 1) / parts.max(1);
    let row_of = |part: i32| (part * of_part, ((part + 1) * of_part).min(count));
    let mut draw_row = |(from, to): (i32, i32), left: i32, top: i32| {
        for (at, letter) in (from..to).zip(code.bytes().skip(from as usize)) {
            let Some((_, rows)) = LETTERS.iter().find(|(known, _)| *known == letter) else { continue };
            let left = left + (at - from) * (width + 1);
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                if face.is_dark(rows, x, y) {
                    canvas.dot(left + x, top + y, Ink::Dark);
                }
            }
        }
    };
    if is_whole {
        let room = area.width - row_width(count);
        let gap = if parts > 1 { (room / (parts - 1)).min(9) } else { 0 };
        let place = area.center(row_width(count) + gap * (parts - 1), height);
        for part in 0..parts {
            let (from, to) = row_of(part);
            let left = place.x + from * (width + 1) + part * gap;
            draw_row((from, to), left, place.y);
        }
        // A dash between two groups, where there is air on both sides of it.
        for part in 1..parts {
            let left = place.x + row_of(part).0 * (width + 1) + (part - 1) * gap;
            if gap >= 6 {
                canvas.fill(Area::new(left + 1, place.y + height / 2 - 1, gap - 3, 2), Ink::Dark);
            }
        }
        return;
    }
    let gap = ((area.height - parts * height) / parts).clamp(LEAST_GAP, 5);
    let mut top = area.center(area.width, parts * (height + gap) - gap).y;
    for part in 0..parts {
        let (from, to) = row_of(part);
        // They begin under one another, also the last one with fewer letters.
        draw_row((from, to), area.center(row_width(of_part), height).x, top);
        top += height + gap;
    }
}
