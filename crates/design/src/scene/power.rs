// SPDX-License-Identifier: GPL-3.0-only

//! The device itself: its SD card, its battery and its alarm.

use crate::{
    Drawing,
    curve::{WHOLE, bow, fall, mix, part, settle, sway, swing},
    drawing,
    frame::Ink,
    signal::Signal,
};

use super::{GESTURE, Time, stage::Stage};

/// The row where the device begins, with the slot in it.
const SLOT: i32 = 6;
/// The first row of the card when it is out, and how much deeper it goes. What is left of it can be pushed with a nail.
const OUT: i32 = -14;
const DEEP: i32 = 14;

/// Its contacts go in first.
fn sd_card(stage: &mut Stage<'_>, y: i32) {
    const HIGH: i32 = 18;
    stage.body(-7, y, 14, HIGH);
    stage.fill(-5, y + 2, 10, HIGH - 4, Ink::Clear);
    for x in [-4, -1, 2] {
        stage.dark(x, y + HIGH - 6, 2, 4);
    }
    // One corner is cut, so that it only goes in one way.
    for cut in 0..4 {
        stage.fill(3 + cut, y + HIGH - 1 - cut, 4, 1, Ink::Clear);
    }
    stage.line((2, y + HIGH - 2), (5, y + HIGH - 5), 2);
}

/// `inside` says how deep the card is, from 0 to [`WHOLE`].
fn slot(stage: &mut Stage<'_>, inside: i32) {
    let half = (stage.half - 1).min(15);
    let y = OUT + mix(0, DEEP, inside);
    stage.body(-half, SLOT, 2 * half, 6);
    stage.fill(-8, SLOT, 16, 2, Ink::Clear);
    stage.fill(half - 4, SLOT + 3, 2, 1, Ink::Clear);
    sd_card(&mut stage.over(SLOT + 2), y);
}

pub(super) fn card_in(stage: &mut Stage<'_>, time: Time) {
    const GOES: u32 = 360;
    let inside = match time.gesture() {
        // It goes a little too deep and comes back, as the spring in there does.
        Some(at) if at < GOES => fall(part(at, 0, GOES)) + WHOLE / 7 * i32::from(at + 60 > GOES),
        Some(at) => WHOLE - settle(part(at, GESTURE - 400, 400)),
        None => 0,
    };
    slot(stage, inside);
}

pub(super) fn card_out(stage: &mut Stage<'_>, time: Time) {
    const WAITS: u32 = 80;
    let inside = match time.gesture() {
        Some(at) => {
            let pushed = WHOLE / 7 * i32::from((1..WAITS).contains(&at));
            WHOLE + pushed - settle(part(at, WAITS, 320)) + sway(part(at, GESTURE - 300, 300))
        }
        None => 0,
    };
    slot(stage, inside);
}

const BOLT: Drawing<'static> = drawing!(
    "...##."
    "..##.."
    ".##..."
    ".#####"
    "#####."
    "...##."
    "..##.."
    ".##..."
    ".#...."
);

/// A battery with a small sea in it. More of it comes up from there again and again, for as long as it charges.
pub(super) fn charges(stage: &mut Stage<'_>, time: Time, percent: u8) {
    const RISES: u32 = 1_600;
    /// The first column and row of its inside, and how wide and high that is.
    const INSIDE: (i32, i32, i32, i32) = (-6, -7, 12, 17);
    let (left, top, wide, high) = INSIDE;
    stage.dark(-3, top - 4, 6, 2);
    stage.frame(left - 2, top - 2, wide + 4, high + 4);
    let bottom = top + high;
    let level = mix(0, high, WHOLE * i32::from(percent.min(100)) / 100);
    let new = if percent >= 100 || time.rests() {
        level
    } else {
        mix(level, high, settle(part(time.now % RISES, 0, RISES - 300)))
    };
    for column in 0..wide {
        let wave = |level: i32| {
            let is_level = level <= 0 || level >= high;
            if is_level || time.rests() {
                level
            } else {
                level + swing(time.now % 1_100 + 110 * column as u32, 1_100, 1)
            }
        };
        let (new, level) = (wave(new).clamp(0, high), wave(level).clamp(0, high));
        stage.dark(left + column, bottom - new, 1, new);
        stage.thin(left + column, bottom - new, 1, new - level);
    }
    let (x, y) = (-BOLT.width() / 2, top + (high - BOLT.height()) / 2);
    // With a clear line around it, it is the same over water and over nothing.
    for (column, row) in BOLT.dots() {
        stage.fill(x + column - 1, y + row - 1, 3, 3, Ink::Clear);
    }
    stage.draw(&BOLT, x, y);
}

/// To the one side and to the other, for as long as the alarm has its light and its notes on.
pub(super) fn shake(time: Time) -> i32 {
    const SHAKES: u32 = 45;
    let is_loud = !time.rests() && Signal::Alarm.pattern().is_lit(time.age);
    if is_loud { [1, -1][(time.age / SHAKES % 2) as usize] } else { 0 }
}

/// An alarm clock. It shakes with the light and the notes of the alarm.
pub(super) fn rings(stage: &mut Stage<'_>, time: Time) {
    let age = if time.rests() { time.now } else { time.age };
    let is_loud = Signal::Alarm.pattern().is_lit(age);
    let x = shake(time);
    for side in [-1, 1] {
        stage.line((x + side * 5 - 1, 8), (x + side * 7 - 1, 11), 2);
        stage.disc(x + side * 6, -7, 4, Ink::Dark);
        if is_loud {
            let far = mix(0, 3, bow(part(age % 250, 0, 250)));
            for up in [0, 5] {
                let y = -12 + 2 * up;
                stage.line((side * (12 + far), y + up / 5), (side * (15 + far), y - 2 + up * 2 / 5), 1);
            }
        }
    }
    stage.disc(x, 1, 10, Ink::Clear);
    stage.disc(x, 1, 9, Ink::Dark);
    stage.disc(x, 1, 7, Ink::Clear);
    stage.dark(x, -4, 1, 6);
    stage.dark(x, 1, 5, 1);
}
