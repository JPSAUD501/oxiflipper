// SPDX-License-Identifier: GPL-3.0-only

//! What has to be near, or touch: cards and round keys.

use crate::{
    Icon,
    curve::{mix, part, settle, sway, swing},
    frame::Ink,
    message::Progress,
};

use super::{
    Time,
    air::{REACH, shift},
    stage::{BOTH, ROUND, Stage, Waves},
};

/// How long a thing takes to get there, and when it leaves again.
const COMES: u32 = 420;
const LEAVES: u32 = 1_350;

/// How near it is, from 0 for far to all of it.
fn nearness(time: Time) -> i32 {
    let near = |at| settle(part(at, 0, COMES)) - sway(part(at, LEAVES, 450));
    time.beckons().map_or(crate::curve::WHOLE, near)
}

/// The back of the device looks for it with waves of its own, and a card comes close to it.
pub(super) fn nears(stage: &mut Stage<'_>, time: Time, icon: Icon) {
    let half = stage.half.min(REACH);
    let near = Icon::SIZE + 7 - half;
    let far = (half - Icon::SIZE).max(near + 3);
    let x = mix(far, near, nearness(time));
    // Nothing goes through the card.
    let to = x - Icon::SIZE + half + 2;
    let waves = Waves { x: -half - 4, y: 0, from: 9, to, sides: &[1], open: 6, thick: 2, apart: 6, shift: 0 };
    stage.waves(Waves { shift: shift(time, waves.apart), ..waves });
    stage.icon(icon, x, 0);
    stage.body(-half, -10, 4, 20);
}

/// What was read is there, and what is still to come is thin. The light of a scanner goes over all of it for as long as
/// it is at work.
pub(super) fn reads(stage: &mut Stage<'_>, time: Time, icon: Icon, progress: Option<Progress>) {
    /// How long it takes from the place where a card waits to the middle.
    const ARRIVES: u32 = 200;
    let from = if stage.half < 16 { 0 } else { Icon::SIZE + 8 - stage.half.min(REACH) };
    let x = mix(from, 0, settle(part(time.age, 0, ARRIVES)));
    stage.icon(icon, x, 0);
    let done = match progress {
        Some(Progress::Known(percent) | Progress::Paused(percent)) => i32::from(percent.min(100)),
        _ => 100,
    };
    let edge = Icon::SIZE * (2 * done - 100) / 100;
    stage.thin(x - Icon::SIZE, edge, 2 * Icon::SIZE, Icon::SIZE - edge);
    if !matches!(progress, Some(Progress::Paused(_))) {
        // Where it is at rest says how far it is, too.
        let row = if time.rests() { edge } else { swing(time.now, 1_500, Icon::SIZE + 1) };
        stage.fill(x - Icon::SIZE, row - 2, 2 * Icon::SIZE, 4, Ink::Clear);
        stage.dark(x - Icon::SIZE - 2, row - 1, 2 * Icon::SIZE + 4, 2);
    }
}

/// The device is the card, and goes to a reader on the wall.
pub(super) fn shows(stage: &mut Stage<'_>, time: Time, icon: Icon) {
    let half = stage.half.min(REACH);
    let x = Icon::SIZE - half;
    stage.icon(icon, x, 0);
    // In a narrow place there is either the reader or what goes to it, and the waves say more.
    let has_reader = half >= 16;
    let to = if has_reader { 2 * half - 16 } else { 2 * half - 11 };
    let waves = Waves { x, y: 0, from: 11, to, sides: &[1], open: 5, thick: 2, apart: 6, shift: 0 };
    stage.waves(Waves { shift: shift(time, waves.apart), ..waves });
    if !has_reader {
        return;
    }
    stage.body(half - 5, -10, 5, 20);
    stage.fill(half - 3, -7, 1, 2, Ink::Clear);
    stage.fill(half - 3, -2, 1, 7, Ink::Clear);
}

const PAD: i32 = 9;
const KEY: i32 = 6;

/// A round key with its handle, and the pad it goes on.
fn key(stage: &mut Stage<'_>, x: i32, y: i32) {
    stage.disc(x, y, KEY + 1, Ink::Clear);
    stage.line((x + 2, y - 5), (x + 7, y - 10), 5);
    stage.disc(x, y, KEY, Ink::Dark);
    stage.disc(x, y, KEY - 1, Ink::Clear);
    stage.disc(x, y, KEY - 2, Ink::Dark);
}

fn pad(stage: &mut Stage<'_>, x: i32, y: i32) {
    stage.disc(x, y, PAD, Ink::Dark);
    stage.disc(x, y, PAD - 2, Ink::Clear);
    stage.disc(x, y, 1, Ink::Dark);
}

pub(super) fn touches(stage: &mut Stage<'_>, time: Time) {
    const HITS: u32 = 330;
    let near = nearness(time);
    let far = (stage.half - 10).min(6);
    pad(stage, -2, 1);
    let is_there = time.beckons().filter(|at| (HITS..LEAVES).contains(at));
    if let Some(at) = is_there {
        // As it touches, a ring goes out, once.
        let went = PAD + 1 + ((at - HITS) / 45) as i32;
        if went < 16 {
            stage.waves(Waves {
                x: -2,
                y: 1,
                from: went,
                to: went + 1,
                sides: BOTH,
                open: ROUND,
                thick: 1,
                apart: 1,
                shift: 0,
            });
        }
    }
    key(stage, -2 + mix(far, 0, near), 1 - mix(9, 0, near));
}

pub(super) fn opens(stage: &mut Stage<'_>, time: Time) {
    const APART: i32 = 7;
    let to = (stage.half - 1).min(16);
    let shift = shift(time, APART);
    if to < PAD + APART {
        // There is no room around it, so the pad itself beats.
        stage.disc(0, 1, PAD + i32::from(shift < 3), Ink::Dark);
    } else {
        stage.waves(Waves { x: 0, y: 1, from: PAD + 3, to, sides: BOTH, open: ROUND, thick: 2, apart: APART, shift });
    }
    pad(stage, 0, 1);
    key(stage, 0, 1);
}
