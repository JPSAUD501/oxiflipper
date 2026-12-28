// SPDX-License-Identifier: GPL-3.0-only

//! What goes through the air: light, radio and Bluetooth.

use crate::{
    Icon,
    curve::{WHOLE, bow, mix, part, settle, sway, swing},
    frame::Ink,
};

use super::{
    Time,
    stage::{BOTH, Stage, Waves},
};

/// How long a wave takes for one dot, in milliseconds. A dot of it is then dark for long enough to be seen, even where the
/// wave is thin. Assumed: nobody measured how fast this display is.
const WAVE: u32 = 40;
/// How long light takes for one dot.
const LIGHT: u32 = 25;
/// The parts of a scene with two things in it are never further apart than this, however wide its place is.
pub(super) const REACH: i32 = 18;
/// What is left free on each side of waves. Closer to the words, a wave would look like a bracket around them.
const AIR: i32 = 2;

/// How far its waves went by now. All that is as far `apart` is the same again.
pub(super) fn shift(time: Time, apart: i32) -> i32 {
    (time.now / WAVE % apart as u32) as i32
}

pub(super) fn sends(stage: &mut Stage<'_>, time: Time, icon: Icon) {
    stage.icon(icon, 0, 0);
    let to = stage.half - AIR - 1;
    let waves = Waves { x: 0, y: 0, from: 12, to, sides: BOTH, open: 5, thick: 2, apart: 6, shift: shift(time, 6) };
    stage.waves(waves);
}

/// The waves come from both sides, and are as high and as thick as what is heard is strong.
pub(super) fn listens(stage: &mut Stage<'_>, time: Time, icon: Icon, strength: u8) {
    stage.icon(icon, 0, 0);
    /// How far over the edge they begin.
    const BEYOND: i32 = 8;
    let strength = i32::from(strength.min(4));
    let far = stage.half - AIR + BEYOND;
    for side in [&[1], &[-1]] as [&'static [i32]; 2] {
        stage.waves(Waves {
            x: -side[0] * far,
            y: 0,
            from: BEYOND + 1,
            to: far - 13,
            sides: side,
            open: 2 + 2 * strength,
            thick: 1 + (strength + 1) / 2,
            apart: 6,
            shift: shift(time, 6),
        });
    }
}

/// A remote that lies on its side, with its lamp to the right, or to the left.
fn remote(stage: &mut Stage<'_>, x: i32, way: i32, is_pressed: bool) {
    const LONG: i32 = 19;
    stage.body(x - LONG / 2, -5, LONG, 10);
    stage.dark(if way > 0 { x + LONG / 2 + 1 } else { x - LONG / 2 - 2 }, -2, 2, 4);
    for column in [-2, 2, 6] {
        for row in [-3, 1] {
            stage.fill(x - way * column - 1, row, 2, 2, Ink::Clear);
        }
    }
    // The key that somebody has the finger on.
    let key = x + way * 5 - 2;
    stage.fill(key, -2, 4, 4, Ink::Clear);
    if is_pressed {
        stage.dark(key + 1, -1, 2, 2);
    }
}

/// Short and long flashes, as those of a code, from the lamp to where they get to. `went` says how far, for the first
/// and for the last one.
fn rays(stage: &mut Stage<'_>, x: i32, way: i32, long: i32, went: (i32, i32)) {
    const CODE: u32 = 0b0011_0111_1001_1011;
    let (first, last) = went;
    for along in 0..long {
        let sent = first - along;
        if sent < 0 || along < last || CODE >> (sent % 16) & 1 == 0 {
            continue;
        }
        for aside in [-1, 0, 1] {
            let y = aside * (2 + along * 3 / 8);
            stage.dark(x + way * along, y - i32::from(aside >= 0), 1, 1 + i32::from(aside == 0));
        }
    }
}

pub(super) fn sends_light(stage: &mut Stage<'_>, time: Time) {
    let half = stage.half.min(REACH);
    remote(stage, 9 - half, 1, true);
    let begins = 21 - half;
    // It never ends, so what comes first has gone by already.
    let went = (time.now / LIGHT % 16) as i32 + 160;
    rays(stage, begins, 1, half - begins, (went, 0));
}

/// The eye is at the top of the device. Somebody presses a key of the remote now and then.
pub(super) fn sees_light(stage: &mut Stage<'_>, time: Time) {
    let half = stage.half.min(REACH);
    stage.dark(-half, -7, 2, 14);
    stage.dark(-half + 2, -5, 1, 10);
    stage.dark(-half + 3, -3, 1, 6);
    const PRESSED: u32 = 250;
    const UP: u32 = 1_000;
    let pressed = time.beckons();
    let is_pressed = pressed.is_none_or(|at| (PRESSED..UP).contains(&at));
    remote(stage, half - 9, -1, is_pressed);
    let begins = half - 21;
    let far = |at: u32, from: u32| (at.saturating_sub(from) / LIGHT) as i32;
    let went = match pressed {
        None => (160, 0),
        Some(at) if at < PRESSED => (-1, 0),
        Some(at) => (far(at, PRESSED), far(at, UP)),
    };
    rays(stage, begins, -1, begins + half - 5, went);
}

/// A lens goes over many small things, and what is under it is large.
pub(super) fn searches(stage: &mut Stage<'_>, time: Time) {
    const APART: i32 = 6;
    const LENS: i32 = 6;
    let half = stage.half.min(REACH);
    // Two ways that never meet at the same time, so it does not go around in a circle.
    let (x, y) = (swing(time.now, 3_200, half - LENS - 4) - 2, swing(time.now, 2_100, 4) - 2);
    let far = |column: i32, row: i32| (column - x) * (column - x) + (row - y) * (row - y);
    let columns = (half - 1) / APART;
    let each = |stage: &mut Stage<'_>, show: &dyn Fn(&mut Stage<'_>, i32, i32)| {
        for column in -columns..=columns {
            for row in -1..=1 {
                show(stage, column * APART, row * APART);
            }
        }
    };
    each(stage, &|stage, column, row| stage.dot(column, row));
    stage.line((x + 4, y + 4), (x + 8, y + 8), 2);
    stage.circle(x, y, LENS);
    each(stage, &|stage, column, row| {
        // It is large only where all of it is in the lens.
        if far(column, row) < 12 {
            stage.dark(column - 1, row - 1, 3, 3);
        }
    });
}

/// Something goes around the rune, before it and behind it.
pub(super) fn looks(stage: &mut Stage<'_>, time: Time) {
    const AROUND: u32 = 1_400;
    let wide = stage.half.min(REACH) - 2;
    stage.icon(Icon::Bluetooth, 0, 0);
    for (behind, size) in [(320, 1), (240, 1), (160, 2), (80, 2), (0, 3)] {
        let at = time.now % AROUND + AROUND - behind;
        let (x, y) = (swing(at, AROUND, wide), swing(at + AROUND / 4, AROUND, 6));
        if y > 0 || x.abs() > 7 {
            stage.fill(x - size / 2 - 1, y - size / 2 - 1, size + 2, size + 2, Ink::Clear);
            stage.dark(x - size / 2, y - size / 2, size, size);
        }
    }
}

/// The one that was found comes up beside it, and something goes to and fro between the two.
pub(super) fn links(stage: &mut Stage<'_>, time: Time, icon: Icon) {
    const COMES: u32 = 280;
    const TALKS: u32 = 1_200;
    let half = stage.half.min(REACH);
    stage.icon(Icon::Bluetooth, 5 - half, 0);
    // It rises from behind an edge just under it, so it never touches what is below the scene.
    stage.over(11).icon(icon, half - 9, mix(20, 0, settle(part(time.age, 0, COMES))));
    if time.age < COMES {
        return;
    }
    let (from, to) = (12 - half, half - 16);
    let at = part(time.now % TALKS, 0, TALKS);
    let at = if time.rests() { WHOLE / 2 } else { sway(if 2 * at < WHOLE { 2 * at } else { 2 * (WHOLE - at) }) };
    for column in (from..=to).step_by(3) {
        stage.dot(column, 0);
    }
    let x = mix(from, to, at);
    let size = mix(2, 4, bow(at));
    stage.dark(x - size / 2, -size / 2, size, size);
}
