// SPDX-License-Identifier: GPL-3.0-only

//! How things end. Whatever went on falls together into a line, and the line becomes what is to say: it bends into a
//! check, it rises to a warning, or it stands as a square. So the end is not another picture in the place of the first
//! one, but what became of it.

use crate::{
    Icon,
    curve::{WHOLE, fall, mix, part, settle},
    message::Scale,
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
/// How far the ends of the line are from its middle, beside an icon at twice its size.
const LINE: i32 = 9;

impl Scale {
    /// The same for an icon of this size, of something drawn for one at twice its size.
    const fn of(self, dots: i32) -> i32 {
        dots * self as i32 / Self::Large as i32
    }
}

pub(super) fn draw(
    stage: &mut Stage<'_>,
    scale: Scale,
    age: u32,
    ending: Ending,
    deed: Option<Scene>,
    of: Option<Scene>,
) {
    let mut age = age;
    if let Some(deed) = deed {
        if age < DEED {
            return deed.draw(stage, Time { age, now: age }, None);
        }
        age -= DEED;
    }
    if let Some(of) = of {
        if age < FOLDS {
            return fold(stage, scale, of, ending, fall(part(age, 0, FOLDS)));
        }
        age -= FOLDS;
    }
    let (line, tall) = (scale.of(LINE), scale.of(TALL));
    let grown = settle(part(age, 0, GROWS));
    let after = age.saturating_sub(GROWS);
    match ending {
        Ending::Done | Ending::Half if age < GROWS => match of {
            Some(_) => check(stage, scale, grown, line),
            // As a hand writes it, from left to right.
            None => check(stage, scale, WHOLE, mix(-line, line, grown)),
        },
        Ending::Done => {
            stage.own_icon(Icon::Check, scale, 0, 0);
            if after < SHINE {
                shine(stage, scale, after);
            }
        }
        Ending::Half => stage.own_icon(Icon::Check, scale, 0, 0),
        Ending::Failed => {
            // It shakes its head.
            let aside = [2, -2, 1].get((after / STEP) as usize).copied().unwrap_or(0);
            let is_grown = age >= GROWS;
            stage.own_icon(Icon::Warning, scale, if is_grown { aside } else { 0 }, 0);
            if !is_grown {
                stage.press(line - 1, -1, 2 * line, mix(2, 2 * line, grown));
            }
        }
        Ending::Stopped => {
            stage.own_icon(Icon::Stop, scale, 0, 0);
            if age < GROWS {
                stage.press(-1, -1, tall, mix(1, tall, grown));
                stage.press(0, 1, tall, mix(1, tall, grown));
            }
        }
    }
    if ending == Ending::Half {
        // What is not there is thin.
        stage.thin(1, -line, line, 2 * line);
    }
}

/// All of the scene that was falls together. What failed falls to the ground, and what ended well meets in the middle.
fn fold(stage: &mut Stage<'_>, scale: Scale, of: Scene, ending: Ending, folded: i32) {
    // A cable that was to go in is in by now.
    of.draw(stage, Time { age: if of.is_a_deed() { DEED } else { LATE }, now: 0 }, None);
    let line = scale.of(LINE);
    let low = mix(TALL, 0, folded);
    let wide = mix(stage.half, line, folded);
    if ending == Ending::Failed {
        // The ground of a large warning is under the scene.
        stage.press(line - 1, -1, TALL + line, mix(TALL + line, 0, folded));
        stage.press(line, 1, TALL - line, 0);
    } else {
        stage.press(-1, -1, TALL, low);
        stage.press(0, 1, TALL, low);
    }
    if low <= 1 {
        let y = if ending == Ending::Failed { line - 2 } else { -1 };
        stage.dark(-wide, y, 2 * wide, 2);
    }
}

/// A line that bends into a check, as far as column `to`.
fn check(stage: &mut Stage<'_>, scale: Scale, bent: i32, to: i32) {
    /// Its ends and its corner, and the row that each gets to.
    const ENDS: [(i32, i32); 3] = [(-9, -2), (-2, 4), (8, -6)];
    let [(first, left), (corner, low), (last, right)] = ENDS.map(|(x, y)| (scale.of(x), mix(0, scale.of(y), bent)));
    let thick = mix(2, scale.of(4), bent);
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
pub(super) fn shine(stage: &mut Stage<'_>, scale: Scale, age: u32) {
    const FAR: i32 = 5;
    let first = mix(0, FAR, settle(part(age, 0, SHINE)));
    let last = mix(0, FAR, fall(part(age, 0, SHINE)));
    for (x, y, aside, up) in LIGHT {
        for at in last..first {
            stage.dot(scale.of(x) + aside * at, scale.of(y) + up * at);
        }
    }
}
