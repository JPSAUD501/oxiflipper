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
    air::shift,
    stage::{Piece, ROUND, Sides, Stage, Waves},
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
    let half = stage.reach;
    let near = Icon::SIZE + 7 - half;
    let far = (half - Icon::SIZE).max(near + 3);
    let x = mix(far, near, nearness(time));
    // Nothing goes through the card.
    let to = x - Icon::SIZE + half + 2;
    let waves = Waves { sides: Sides::Right, open: 6, thick: 2, apart: 6 };
    stage.waves((-half - 4, 0), (9, to), shift(time), waves);
    stage.icon(icon, x, 0);
    stage.body(-half, -10, 4, 20);
}

/// What was read is there, and what is still to come is thin. The light of a scanner goes over all of it for as long as
/// it is at work.
pub(super) fn reads(stage: &mut Stage<'_>, time: Time, icon: Icon, progress: Option<Progress>) {
    /// How long it takes from the place where a card waits to the middle.
    const ARRIVES: u32 = 200;
    let from = if stage.half < 16 { 0 } else { Icon::SIZE + 8 - stage.reach };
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
    /// On the wall, from its right edge.
    const READER: [Piece; 3] = [Piece::body(-5, -10, 5, 20), Piece::clear(-3, -7, 1, 2), Piece::clear(-3, -2, 1, 7)];
    let half = stage.reach;
    let x = Icon::SIZE - half;
    stage.icon(icon, x, 0);
    // In a narrow place there is either the reader or what goes to it, and the waves say more.
    let has_reader = half >= 16;
    let to = if has_reader { 2 * half - 16 } else { 2 * half - 11 };
    stage.waves((x, 0), (11, to), shift(time), Waves { sides: Sides::Right, open: 5, thick: 2, apart: 6 });
    if has_reader {
        stage.build(half, 0, &READER);
    }
}

/// How far the contact goes from its middle.
const ROUND_PAD: i8 = 9;
const PAD: [Piece; 3] = [Piece::disc(0, 0, ROUND_PAD), Piece::hole(0, 0, ROUND_PAD - 2), Piece::disc(0, 0, 1)];
/// A round key with its handle, and a clear line around it.
const KEY: [Piece; 5] = [
    Piece::hole(0, 0, 7),
    Piece::line((2, -5), (7, -10), 5),
    Piece::disc(0, 0, 6),
    Piece::hole(0, 0, 5),
    Piece::disc(0, 0, 4),
];

pub(super) fn touches(stage: &mut Stage<'_>, time: Time) {
    const HITS: u32 = 330;
    let near = nearness(time);
    let far = (stage.half - 10).min(6);
    stage.build(-2, 1, &PAD);
    if let Some(at) = time.beckons().filter(|at| (HITS..LEAVES).contains(at)) {
        // As it touches, a ring goes out, once.
        let went = i32::from(ROUND_PAD) + 1 + ((at - HITS) / 45) as i32;
        if went < 16 {
            let ring = Waves { sides: Sides::Both, open: ROUND, thick: 1, apart: 1 };
            stage.waves((-2, 1), (went, went + 1), 0, ring);
        }
    }
    stage.build(-2 + mix(far, 0, near), 1 - mix(9, 0, near), &KEY);
}

pub(super) fn opens(stage: &mut Stage<'_>, time: Time) {
    const WAVES: Waves = Waves { sides: Sides::Both, open: ROUND, thick: 2, apart: 7 };
    let (pad, apart) = (i32::from(ROUND_PAD), i32::from(WAVES.apart));
    let to = (stage.half - 1).min(16);
    let shift = shift(time);
    if to < pad + apart {
        // There is no room around it, so the pad itself beats.
        stage.disc(0, 1, pad + i32::from(shift % apart < 3), Ink::Dark);
    } else {
        stage.waves((0, 1), (pad + 3, to), shift, WAVES);
    }
    stage.build(0, 1, &PAD);
    stage.build(0, 1, &KEY);
}
