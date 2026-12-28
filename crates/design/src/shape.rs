// SPDX-License-Identifier: GPL-3.0-only

//! Shapes with corners anywhere between the dots, for what moves less than a dot at a time.

use crate::{Area, Canvas, Ink, WIDTH};

/// A place in sixteenths of a dot, from the corner of the canvas.
pub(crate) type Corner = (i16, i16);

const DOT: i32 = 16;
/// Along how many lines each row is looked at.
const LINES: i32 = 4;

pub(crate) fn corner((x, y): (f32, f32)) -> Corner {
    let near = |at: f32| round(at * DOT as f32).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
    (near(x), near(y))
}

/// The whole number that is nearest.
pub(crate) fn round(number: f32) -> i32 {
    (if number < 0.0 { number - 0.5 } else { number + 0.5 }) as i32
}

/// Each dot of which at least half is in the shape, whichever way its corners go around it.
pub(crate) fn fill(canvas: &mut Canvas<'_>, corners: &[Corner], ink: Ink) {
    let size = (canvas.width(), canvas.height());
    spans(corners, size, |row, from, long| canvas.fill(Area::new(from, row, long, 1), ink));
}

/// Clears the same dots and those beside them, which keeps the shape apart from what is behind it.
pub(crate) fn clear_around(canvas: &mut Canvas<'_>, corners: &[Corner]) {
    let size = (canvas.width(), canvas.height());
    spans(corners, size, |row, from, long| {
        canvas.fill(Area::new(from - 1, row, long + 2, 1), Ink::Clear);
        canvas.fill(Area::new(from, row - 1, long, 3), Ink::Clear);
    });
}

/// Gives the dots that are beside each other: their row, the first column and how many they are.
fn spans(corners: &[Corner], (width, height): (i32, i32), mut give: impl FnMut(i32, i32, i32)) {
    let Some(last) = corners.last() else { return };
    // Only the dots where it can be. The display shows many of these pictures one after the other.
    let ends = |way: fn(&Corner) -> i16, most: i32| {
        let ends = corners.iter().map(way).fold((i16::MAX, i16::MIN), |(low, high), at| (low.min(at), high.max(at)));
        (i32::from(ends.0).div_euclid(DOT).clamp(0, most), (i32::from(ends.1).div_euclid(DOT) + 1).clamp(0, most))
    };
    let (left, right) = ends(|corner| corner.0, width.clamp(0, WIDTH as i32));
    let (top, bottom) = ends(|corner| corner.1, height.max(0));
    for row in top..bottom {
        // How much more of each dot is covered than of the one before it, over all the lines of this row.
        let mut more = [0i16; WIDTH + 1];
        let (from, to) = (row * DOT, (row + 1) * DOT);
        let mut before = last;
        for corner in corners {
            let (y0, y1) = (i32::from(before.1), i32::from(corner.1));
            let (x0, x1) = (i32::from(before.0), i32::from(corner.0));
            before = corner;
            if y0 == y1 || y0.max(y1) <= from || y0.min(y1) > to {
                continue;
            }
            for line in 0..LINES {
                let y = from + (2 * line + 1) * DOT / LINES / 2;
                if (y0 <= y) == (y1 <= y) {
                    continue;
                }
                let x = (x0 + (x1 - x0) * (y - y0) / (y1 - y0)).clamp(left * DOT, right * DOT);
                let (column, inside) = ((x / DOT) as usize, x % DOT);
                let way = if y1 > y0 { 1 } else { -1 };
                more[column] += (way * (DOT - inside)) as i16;
                if let Some(next) = more.get_mut(column + 1) {
                    *next += (way * inside) as i16;
                }
            }
        }
        let (mut covered, mut from) = (0, left);
        for column in left..right {
            covered += i32::from(more[column as usize]);
            if 2 * covered.abs() < DOT * LINES {
                if column > from {
                    give(row, from, column - from);
                }
                from = column + 1;
            }
        }
        if right > from {
            give(row, from, right - from);
        }
    }
}
