// SPDX-License-Identifier: GPL-3.0-only

//! The body of the dolphin, all of it in thousandths of its size, which is how long it is from its beak to where the tail
//! fin begins. `tools/dolphin` draws the theme from the same numbers.

/// How far along the body, and how far from the line through it.
pub type Curve = [(i16, i16)];

/// How far the back and the belly are from the line, by the way from the beak to the tail.
#[rustfmt::skip]
pub const BACK: [(i16, i16); 12] = [
    (0, 12), (20, 26), (80, 32), (120, 50), (150, 112), (200, 158),
    (300, 182), (440, 176), (600, 132), (760, 74), (900, 38), (1000, 30),
];
#[rustfmt::skip]
pub const BELLY: [(i16, i16); 12] = [
    (0, 12), (20, 30), (80, 44), (130, 66), (190, 108), (280, 142),
    (400, 158), (540, 134), (680, 88), (800, 52), (920, 32), (1000, 28),
];
/// Where the dark of the back ends and the light of the belly begins, as far from the line as here. It is the mouth, too.
#[rustfmt::skip]
pub const SIDE: [(i16, i16); 9] = [
    (0, 0), (100, -6), (150, 10), (185, 22), (225, -18), (300, -52), (460, -66), (700, -50), (820, -56),
];
/// The part of the way on which there is a light belly.
pub const LIGHT: (i16, i16) = (35, 840);

/// From the front of its foot, over the tip, and back under it.
#[rustfmt::skip]
pub const BACK_FIN: [(i16, i16); 9] = [
    (360, 140), (420, 215), (480, 265), (550, 300), (620, 315), (590, 262), (580, 210), (600, 150), (600, 80),
];
#[rustfmt::skip]
pub const TAIL_FIN: [(i16, i16); 13] = [
    (950, 30), (1000, 55), (1050, 105), (1120, 150), (1200, 170), (1150, 95), (1115, 0),
    (1140, -85), (1180, -150), (1100, -130), (1040, -90), (1000, -50), (950, -30),
];
/// Lying along the body, from its root back.
#[rustfmt::skip]
pub const CHEST_FIN: [(i16, i16); 8] = [
    (-35, 0), (0, 42), (70, 44), (140, 28), (205, -10), (130, -30), (60, -36), (0, -34),
];
/// Where its root is, and the middle of the eye.
pub const CHEST: (i16, i16) = (345, -75);
pub const EYE: (i16, i16) = (225, 82);

/// Between the points of a curve, without corners. Both are in parts of the size.
pub const fn along(curve: &Curve, at: f32) -> f32 {
    let last = curve.len() - 1;
    if at <= part(curve[0].0) {
        return part(curve[0].1);
    }
    if at >= part(curve[last].0) {
        return part(curve[last].1);
    }
    let mut next = 1;
    while part(curve[next].0) < at {
        next += 1;
    }
    let ((from, low), (to, high)) = (point(curve, next - 1), point(curve, next));
    let width = to - from;
    let t = (at - from) / width;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * low
        + (t3 - 2.0 * t2 + t) * width * slope(curve, next - 1)
        + (3.0 * t2 - 2.0 * t3) * high
        + (t3 - t2) * width * slope(curve, next)
}

/// From the point before this one to the one after it.
const fn slope(curve: &Curve, at: usize) -> f32 {
    let after = if at + 1 < curve.len() { at + 1 } else { at };
    let (before, after) = (point(curve, at.saturating_sub(1)), point(curve, after));
    (after.1 - before.1) / (after.0 - before.0)
}

const fn point(curve: &Curve, at: usize) -> (f32, f32) {
    (part(curve[at].0), part(curve[at].1))
}

/// From thousandths.
pub const fn part(thousandths: i16) -> f32 {
    thousandths as f32 / 1000.0
}
