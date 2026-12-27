// SPDX-License-Identifier: GPL-3.0-only

//! What is about a computer: its keys, its pointer, its cable, and waiting for it.

use crate::{
    Drawing,
    curve::{bow, fall, mix, part, settle, swing},
    drawing,
    frame::Ink,
};

use super::{Time, air::REACH, stage::Stage};

const POINTER: Drawing<'static> = drawing!(
    "#......"
    "##....."
    "###...."
    "####..."
    "#####.."
    "######."
    "####..."
    "#..##.."
    "...##.."
);

/// The inside of its display is 22 by 11 dots, from -11, -9 on.
fn monitor(stage: &mut Stage<'_>) {
    stage.frame(-13, -11, 26, 15);
}

/// A foot under it, for when there is no keyboard.
fn foot(stage: &mut Stage<'_>) {
    stage.dark(-2, 4, 4, 3);
    stage.dark(-7, 7, 14, 2);
}

/// Words come up on it, a letter at a time, and the key of each goes down.
pub(super) fn types(stage: &mut Stage<'_>, time: Time) {
    const LETTER: u32 = 100;
    const LETTERS: u32 = 10;
    monitor(stage);
    // Three lines are there from the start, so that a still picture says it too.
    let typed = time.now / LETTER + 2 * LETTERS + 6;
    let line = typed / LETTERS;
    for (behind, row) in [(2, -8), (1, -4), (0, 0)] {
        let first = (line - behind) * LETTERS;
        for letter in first..typed.min(first + LETTERS) {
            // Words of no language: they only have to be of different lengths.
            if letter * 7 % 11 > 1 {
                stage.dark(-10 + 2 * (letter - first) as i32, row, 2, 1);
            }
        }
    }
    let cursor = (typed % LETTERS) as i32;
    stage.dark(-10 + 2 * cursor, -1, 1, 3);
    stage.body(-13, 5, 26, 7);
    let pressed = (typed * 5 % 14) as i32;
    for key in 0..14 {
        let (x, y) = (-11 + key % 7 * 3 + key / 7, 6 + key / 7 * 3);
        if key != pressed || time.rests() {
            stage.fill(x, y, 2, 2, Ink::Clear);
        }
    }
}

pub(super) fn points(stage: &mut Stage<'_>, time: Time) {
    monitor(stage);
    foot(stage);
    let (x, y) = (swing(time.now, 2_600, 7), swing(time.now, 1_900, 3));
    stage.over(3).draw(&POINTER, x - 3, y - 8);
}

/// Nothing came from it yet.
pub(super) fn computer(stage: &mut Stage<'_>, time: Time) {
    const ROUND: u32 = 1_200;
    monitor(stage);
    foot(stage);
    for dot in 0..3 {
        // One after the other, and then all of them rest.
        let up = bow(part((time.now % ROUND + ROUND - 130 * dot) % ROUND, 0, 420));
        stage.dark(-8 + 6 * dot as i32, -4 - mix(0, 3, up), 3, 3);
    }
}

/// A plug on its cable goes into the device, and the person sees it do so.
pub(super) fn plugs(stage: &mut Stage<'_>, time: Time) {
    const GOES: u32 = 330;
    const OUT: u32 = 1_300;
    const TIP: i32 = 5;
    let half = stage.half.min(REACH);
    let far = (2 * half - 24).clamp(3, 9);
    let edge = 7 - half;
    // Before it did it, or when the person has seen it often enough, it is in front of the socket.
    let gap = match time.gesture() {
        Some(at) if at < OUT => mix(far, 0, fall(part(at, 0, GOES))),
        Some(at) => mix(0, far, settle(part(at, OUT, 400))),
        None => far.min(4),
    };
    stage.dark(-half, -9, 6, 18);
    stage.dark(edge - 1, -8, 1, 16);
    stage.fill(edge - TIP, -2, TIP, 4, Ink::Clear);
    let x = edge + gap;
    stage.dark(x - TIP, -1, TIP, 2);
    stage.body(x, -5, 10, 10);
    stage.dark(x + 10, -3, 2, 6);
    stage.dark(x + 12, -1, half - x - 12, 2);
    if let Some(at) = time.gesture().filter(|at| (GOES..GOES + 160).contains(at)) {
        // It clicked.
        let far = mix(1, 5, settle(part(at, GOES, 160)));
        for up in [-1, 1] {
            stage.line((edge, up * 8), (edge + far, up * (8 + far)), 1);
        }
    }
}
