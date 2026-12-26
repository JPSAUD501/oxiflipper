// SPDX-License-Identifier: GPL-3.0-only

//! The outline of a key in its real size, for a key that lies on the display. A place is as in landscape, with the
//! shoulder on the left and the cuts on top.

use crate::formats::Format;
use crate::key::Key;

/// The bottom of the blade.
pub const BASE: i32 = 62;
/// How far the mark of a cut goes over the blade, and that of the shoulder.
const MARK: i32 = 5;

/// To dots, of which one is 0.00978 of an inch.
const fn dots(length: u32) -> i32 {
    ((20 * length + 978) / (2 * 978)) as i32
}

const fn half_dots(length: u32) -> i32 {
    ((10 * length + 978) / (2 * 978)) as i32
}

/// The top of the blade, where nothing is cut.
pub const fn top(format: &Format) -> i32 {
    BASE - dots(format.blade)
}

/// The middle of a cut.
pub const fn middle(format: &Format, at: usize) -> i32 {
    dots(format.first + at as u32 * format.apart)
}

/// How deep a cut is.
const fn depth(format: &Format, cut: u8) -> i32 {
    dots((cut - format.from) as u32 * format.deeper)
}

pub fn draw(key: &Key, mut dot: impl FnMut(i32, i32)) {
    let format = key.format();
    let (top, half) = (top(format), half_dots(format.flat));
    let cuts = || key.cuts().iter().enumerate().map(|(at, cut)| (middle(format, at), depth(format, *cut)));
    let end = cuts().next_back().map_or(0, |(middle, depth)| middle + half + depth);
    // How much is cut away at a place. The bottom of a cut is whole however deep the one beside it is, because that is
    // what a sheet promises of two that may be side by side. Around it the deepest cut decides.
    let cut_away = |x: i32| {
        let bottom = cuts().find(|(middle, _)| (x - middle).abs() <= half).map(|(_, depth)| depth);
        let side = cuts().map(|(middle, depth)| depth + half - (x - middle).abs()).max().unwrap_or(0).max(0);
        bottom.unwrap_or(side)
    };
    let mut before = cut_away(0);
    for x in 0..=end {
        let now = cut_away(x);
        // Where it goes down at once there is a line down, and not a gap.
        let from = if now > before { (before + 1).min(now) } else { now };
        let to = if now < before { (before - 1).max(now) } else { now };
        for depth in from..=to {
            dot(x, top + depth);
            if format.has_two_sides {
                dot(x, BASE - depth);
            }
        }
        before = now;
    }
    for (middle, _) in cuts() {
        (top - MARK..=top).for_each(|y| dot(middle, y));
    }
    (top - MARK - 1..=top).for_each(|y| dot(0, y));

    let tip = dots(format.last + format.tip);
    if !format.has_two_sides {
        (0..=tip).for_each(|x| dot(x, BASE));
    }
    (0..=dots(format.tip)).for_each(|step| dot(tip + step, BASE - step));
    if format.stops_at_tip {
        (top..=BASE + 1).for_each(|y| dot(tip, y));
    }
}
