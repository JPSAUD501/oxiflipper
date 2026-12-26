// SPDX-License-Identifier: GPL-3.0-only

//! The pins at the top of the device, as somebody sees them who puts a wire in.

use crate::{
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    letters::{Align, LINE, Weight},
    line::Text,
};

/// The two rows of holes, side by side: 1 to 8, and 9 to 18 (Read in Momentum, `furi_hal_resources.c`).
const GROUPS: [(u8, u8); 2] = [(1, 8), (9, 18)];
const HOLE: i32 = 6;
const HOLES: i32 = 7;
/// Between the two groups, as on the device.
const BETWEEN: i32 = 5;
const AIR: i32 = 3;

type Pins<'a> = [(u8, &'a str)];

/// How wide a number is in front of its word.
fn number_width() -> i32 {
    Weight::Bold.width("18") + 4
}

/// The words go in columns as wide as the widest of them.
fn columns(pins: &Pins<'_>, width: i32) -> (i32, i32) {
    let widest = pins.iter().map(|(_, word)| Weight::Regular.width(word)).max().unwrap_or(0) + number_width();
    let columns = ((width + 6) / (widest + 6)).clamp(1, 3).min(pins.len().max(1) as i32);
    (columns, widest)
}

/// The groups are beside each other where they fit, and one over the other in portrait.
const fn rows(width: i32) -> i32 {
    if width < 18 * HOLE + BETWEEN { 2 } else { 1 }
}

pub(crate) fn height(pins: &Pins<'_>, width: i32) -> i32 {
    let (columns, _) = columns(pins, width);
    let lines = (pins.len() as i32 + columns - 1) / columns;
    rows(width) * (HOLES + 2) - 2 + AIR + lines * LINE
}

/// Each hole that is used is full, and its number and word are under them, from the first to the last.
pub(crate) fn draw(canvas: &mut Canvas<'_>, pins: &Pins<'_>) {
    let width = canvas.width();
    let has_rows = rows(width) == 2;
    let whole = if has_rows { 10 * HOLE } else { 18 * HOLE + BETWEEN };
    let left = (width - whole + 1) / 2;
    for ((first, last), row) in GROUPS.into_iter().zip(0..) {
        for pin in first..=last {
            let place = i32::from(pin - first);
            let (x, y) = match (has_rows, row) {
                (true, row) => (left + place * HOLE, row * (HOLES + 2)),
                (false, 0) => (left + place * HOLE, 0),
                (false, _) => (left + (8 + place) * HOLE + BETWEEN, 0),
            };
            let hole = Area::new(x, y + 1, HOLE - 1, HOLE - 1);
            if pins.iter().any(|(used, _)| *used == pin) {
                canvas.fill(hole, Ink::Dark);
            } else {
                canvas.fill(hole.center(2, 2), Ink::Dark);
            }
        }
    }
    let (columns, widest) = columns(pins, width);
    let top = rows(width) * (HOLES + 2) - 2 + AIR;
    let apart = if columns > 1 { ((width - 4 - columns * widest) / (columns - 1)).min(12) } else { 0 };
    let left = (width - columns * widest - (columns - 1) * apart) / 2;
    for ((pin, word), at) in pins.iter().zip(0..) {
        let (x, y) = (left + at % columns * (widest + apart), top + at / columns * LINE + 1);
        let number = Text::<8>::from_format(format_args!("{pin}"));
        let middle = x + number_width() - 4;
        canvas.write(number.as_str(), middle, y, Align::Right, Weight::Bold);
        canvas.write(word, middle + 4, y, Align::Left, Weight::Regular);
        if !(1..=18).contains(pin) {
            canvas.worsen(Fit::Broken);
        }
    }
}
