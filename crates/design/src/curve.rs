// SPDX-License-Identifier: GPL-3.0-only

//! How far a movement is, in whole numbers. All of it goes by the clock, so a picture that comes late is further along,
//! and nothing goes in slow motion. A passage from one picture to the next, a bar of a list and the end of a scene all
//! move by these few curves, so they look like one thing.

/// How much of a movement there is, whatever its length.
pub(crate) const WHOLE: i32 = 1024;

/// How much of a movement is over that begins `from` milliseconds after 0 and `takes` this long.
#[inline(never)]
pub(crate) fn part(age: u32, from: u32, takes: u32) -> i32 {
    (age.saturating_sub(from).min(takes) * WHOLE as u32 / takes.max(1)) as i32
}

/// Fast at first, and settles: for what comes. It brakes evenly. What there is of a movement is five pictures, and one
/// that brakes harder stands still for the last two.
pub(crate) const fn settle(part: i32) -> i32 {
    let left = WHOLE - part;
    WHOLE - left * left / WHOLE
}

/// Slow at first, and fast at its end: for what falls or leaves.
pub(crate) const fn fall(part: i32) -> i32 {
    part * part / WHOLE
}

/// Slow at both ends: for what goes to and fro.
pub(crate) const fn sway(part: i32) -> i32 {
    part * part / WHOLE * (3 * WHOLE - 2 * part) / WHOLE
}

/// A bow from 0 up to [`WHOLE`] and back to 0.
pub(crate) const fn bow(part: i32) -> i32 {
    4 * part * (WHOLE - part) / WHOLE
}

/// From one number to the other, to the nearest dot.
#[inline(never)]
pub(crate) const fn mix(from: i32, to: i32, part: i32) -> i32 {
    let way = (to - from) * part;
    from + (way + if way < 0 { -WHOLE / 2 } else { WHOLE / 2 }) / WHOLE
}

/// A wave that takes `every` milliseconds: from 0 to `high`, to the other side as far, and back. Two bows are near enough
/// to a sine for a few dots.
pub(crate) fn swing(time: u32, every: u32, high: i32) -> i32 {
    let half = every / 2;
    let up = bow(part(time % half, 0, half));
    mix(0, if (time / half).is_multiple_of(2) { high } else { -high }, up)
}
