// SPDX-License-Identifier: GPL-3.0-only

//! Shapes with corners anywhere between the dots, for what moves less than a dot at a time.

use crate::{Canvas, Ink, WIDTH};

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
    let Some(last) = corners.last() else { return };
    let rows = corners.iter().map(|corner| i32::from(corner.1));
    let (top, bottom) = (rows.clone().min().unwrap_or(0), rows.max().unwrap_or(0));
    let width = canvas.width().min(WIDTH as i32);
    for row in top.div_euclid(DOT).max(0)..=bottom.div_euclid(DOT).min(canvas.height() - 1) {
        // How much more of each dot is covered than of the one before it, over all the lines of this row.
        let mut more = [0i16; WIDTH + 1];
        let (from, to) = (row * DOT, (row + 1) * DOT);
        let mut before = last;
        for corner in corners {
            let [(x0, y0), (x1, y1)] = [*before, *corner].map(|(x, y)| (i32::from(x), i32::from(y)));
            before = corner;
            if y0.max(y1) <= from || y0.min(y1) > to || y0 == y1 {
                continue;
            }
            for line in 0..LINES {
                let y = from + (2 * line + 1) * DOT / LINES / 2;
                if (y0 <= y) == (y1 <= y) {
                    continue;
                }
                let x = (x0 + (x1 - x0) * (y - y0) / (y1 - y0)).clamp(0, width * DOT);
                let (column, inside) = ((x / DOT) as usize, x % DOT);
                let way = if y1 > y0 { 1 } else { -1 };
                more[column] += (way * (DOT - inside)) as i16;
                if let Some(next) = more.get_mut(column + 1) {
                    *next += (way * inside) as i16;
                }
            }
        }
        let mut covered = 0;
        for (column, more) in (0..width).zip(more) {
            covered += i32::from(more);
            if 2 * covered.abs() >= DOT * LINES {
                canvas.dot(column, row, ink);
            }
        }
    }
}
