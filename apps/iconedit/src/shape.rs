// SPDX-License-Identifier: GPL-3.0-only

//! What can be drawn from two dots. Lines, circles and boxes have the dots that Momentum's IconEdit gives them.

use crate::album::Dot;

/// Both ends are in it, and it is the same from either.
pub fn line(one: Dot, other: Dot, each: &mut dyn FnMut(Dot)) {
    let is_steep = (one.1 - other.1).abs() > (one.0 - other.0).abs();
    let turn = |(x, y): Dot| if is_steep { (y, x) } else { (x, y) };
    let (one, other) = (turn(one), turn(other));
    let (first, last) = if one.0 <= other.0 { (one, other) } else { (other, one) };
    let (long, short) = (last.0 - first.0, (last.1 - first.1).abs());
    let (mut left, mut y) = (long / 2, first.1);
    for x in first.0..=last.0 {
        each(turn((x, y)));
        left -= short;
        if left < 0 {
            left += long;
            y += (last.1 - first.1).signum();
        }
    }
}

/// How far it is from one dot to the other, rounded down.
pub fn radius(center: Dot, edge: Dot) -> i32 {
    let (x, y) = (edge.0 - center.0, edge.1 - center.1);
    (x * x + y * y).unsigned_abs().isqrt() as i32
}

pub fn circle(center: Dot, radius: i32, each: &mut dyn FnMut(Dot)) {
    let (mut x, mut y, mut count) = (0, radius, 1 - radius);
    loop {
        for (x, y) in [(x, y), (y, x)] {
            for (x, y) in [(x, y), (-x, y), (x, -y), (-x, -y)] {
                each((center.0 + x, center.1 + y));
            }
        }
        if x >= y {
            return;
        }
        if count >= 0 {
            y -= 1;
            count -= 2 * y;
        }
        x += 1;
        count += 2 * x + 1;
    }
}

/// The upper left corner, and the lower right one.
fn corners(one: Dot, other: Dot) -> (Dot, Dot) {
    ((one.0.min(other.0), one.1.min(other.1)), (one.0.max(other.0), one.1.max(other.1)))
}

pub fn outline(one: Dot, other: Dot, each: &mut dyn FnMut(Dot)) {
    let ((left, top), (right, bottom)) = corners(one, other);
    (left..=right).for_each(|x| [top, bottom].into_iter().for_each(|y| each((x, y))));
    (top..=bottom).for_each(|y| [left, right].into_iter().for_each(|x| each((x, y))));
}

pub fn block(one: Dot, other: Dot, each: &mut dyn FnMut(Dot)) {
    let ((left, top), (right, bottom)) = corners(one, other);
    (top..=bottom).for_each(|y| (left..=right).for_each(|x| each((x, y))));
}
