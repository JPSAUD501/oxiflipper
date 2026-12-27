// SPDX-License-Identifier: GPL-3.0-only

//! How things end. Whatever went on falls together into a line, and the line becomes what is to say: it bends into a
//! check, it rises to a warning, or it stands as a square. So the end is not another picture in the place of the first
//! one, but what became of it.

use crate::{
    Icon,
    curve::{WHOLE, fall, mix, part, settle},
    motion::{FRAME, STEP},
};

use super::{Ending, LATE, Scene, Time, stage::Stage};

/// How long a deed is seen before its end, such as a page that falls into the trash.
const DEED: u32 = 13 * FRAME;
/// How long it takes to become a line, and the line to become the mark.
const FOLDS: u32 = 4 * FRAME;
const GROWS: u32 = 5 * FRAME;
/// How long a check shines, and a warning shakes.
pub(super) const SHINE: u32 = 8 * FRAME;

/// How long the longest of them takes.
pub(super) const fn length(has_deed: bool) -> u32 {
    let deed = if has_deed { DEED } else { 0 };
    deed + FOLDS + GROWS + SHINE
}

/// How far up and down a scene goes.
const TALL: i32 = 14;
/// How far the ends of the line are from its middle.
const LINE: i32 = 9;

pub(super) fn draw(stage: &mut Stage<'_>, age: u32, ending: Ending, deed: Option<Scene>, of: Option<Scene>) {
    let mut age = age;
    if let Some(deed) = deed {
        if age < DEED {
            return deed.draw(stage, Time { age, now: age }, None);
        }
        age -= DEED;
    }
    if let Some(of) = of {
        if age < FOLDS {
            return fold(stage, of, ending, fall(part(age, 0, FOLDS)));
        }
        age -= FOLDS;
    }
    let grown = settle(part(age, 0, GROWS));
    let after = age.saturating_sub(GROWS);
    match ending {
        Ending::Done | Ending::Half if age < GROWS => match of {
            Some(_) => check(stage, grown, LINE),
            // As a hand writes it, from left to right.
            None => check(stage, WHOLE, mix(-LINE, LINE, grown)),
        },
        Ending::Done => {
            stage.icon(Icon::Check, 0, 0);
            if after < SHINE {
                shine(stage, after);
            }
        }
        Ending::Half => stage.icon(Icon::Check, 0, 0),
        Ending::Failed => {
            // It shakes its head.
            let aside = [2, -2, 1].get((after / STEP) as usize).copied().unwrap_or(0);
            let is_grown = age >= GROWS;
            stage.icon(Icon::Warning, if is_grown { aside } else { 0 }, 0);
            if !is_grown {
                stage.press(LINE - 1, -1, 2 * LINE, mix(2, 2 * LINE, grown));
            }
        }
        Ending::Stopped => {
            stage.icon(Icon::Stop, 0, 0);
            if age < GROWS {
                stage.press(-1, -1, TALL, mix(1, TALL, grown));
                stage.press(0, 1, TALL, mix(1, TALL, grown));
            }
        }
    }
    if ending == Ending::Half {
        // What is not there is thin.
        stage.thin(1, -LINE, LINE, 2 * LINE);
    }
}

/// All of the scene that was falls together. What failed falls to the ground, and what ended well meets in the middle.
fn fold(stage: &mut Stage<'_>, of: Scene, ending: Ending, folded: i32) {
    // A cable that was to go in is in by now.
    of.draw(stage, Time { age: if of.is_a_deed() { DEED } else { LATE }, now: 0 }, None);
    let low = mix(TALL, 0, folded);
    let wide = mix(stage.half, LINE, folded);
    if ending == Ending::Failed {
        stage.press(LINE - 1, -1, TALL + LINE, 2 * low);
        stage.press(LINE, 1, TALL - LINE, 0);
    } else {
        stage.press(-1, -1, TALL, low);
        stage.press(0, 1, TALL, low);
    }
    if low <= 1 {
        let y = if ending == Ending::Failed { LINE - 2 } else { -1 };
        stage.dark(-wide, y, 2 * wide, 2);
    }
}

/// A line that bends into a check, as far as column `to`.
fn check(stage: &mut Stage<'_>, bent: i32, to: i32) {
    /// Its ends and its corner, and the row that each gets to.
    const ENDS: [(i32, i32); 3] = [(-9, -2), (-2, 4), (8, -6)];
    let [(first, left), (corner, low), (last, right)] = ENDS.map(|(x, y)| (x, mix(0, y, bent)));
    let thick = mix(2, 4, bent);
    for x in first..=last.min(to) {
        let row = if x < corner {
            mix(left, low, WHOLE * (x - first) / (corner - first))
        } else {
            mix(low, right, WHOLE * (x - corner) / (last - corner))
        };
        stage.dark(x, row - 1, 1, thick);
    }
}

/// Where the light around a check begins, and which way it goes.
const LIGHT: [(i32, i32, i32, i32); 6] =
    [(-9, -9, -1, -1), (0, -11, 0, -1), (10, -9, 1, -1), (-10, 6, -1, 1), (0, 11, 0, 1), (10, 6, 1, 1)];

/// Short lines go away from what is in the middle, fast at first, and are gone at their end.
pub(super) fn shine(stage: &mut Stage<'_>, age: u32) {
    const FAR: i32 = 5;
    let first = mix(0, FAR, settle(part(age, 0, SHINE)));
    let last = mix(0, FAR, fall(part(age, 0, SHINE)));
    for (x, y, aside, up) in LIGHT {
        for at in last..first {
            stage.dot(x + aside * at, y + up * at);
        }
    }
}
