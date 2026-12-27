// SPDX-License-Identifier: GPL-3.0-only

//! How things get from one pose to the next. A story names the few moments that matter, in seconds, and what is between
//! them comes from here: it starts slowly, never goes beyond a pose, and a pose that is there twice is held still.

use std::f32::consts::TAU;

use crate::{
    dolphin::{Dolphin, Eye},
    picture::Point,
    stage::HOME,
};

/// From one value to the next, by their times.
pub fn curve(keys: &[(f32, f32)], time: f32) -> f32 {
    let last = keys.len() - 1;
    if time <= keys[0].0 {
        return keys[0].1;
    }
    let Some(next) = keys.iter().position(|(at, _)| *at > time) else { return keys[last].1 };
    let (from, to) = (keys[next - 1], keys[next]);
    let steep = |at: usize| (keys[at + 1].1 - keys[at].1) / (keys[at + 1].0 - keys[at].0).max(f32::EPSILON);
    // It stands still for a moment where it turns, and at both ends. Elsewhere it goes through.
    let slope = |at: usize| {
        if at == 0 || at == last {
            return 0.0;
        }
        let (before, after) = (steep(at - 1), steep(at));
        if before * after <= 0.0 { 0.0 } else { 2.0 * before * after / (before + after) }
    };
    let width = to.0 - from.0;
    let t = (time - from.0) / width;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * from.1
        + (t3 - 2.0 * t2 + t) * width * slope(next - 1)
        + (3.0 * t2 - 2.0 * t3) * to.1
        + (t3 - t2) * width * slope(next)
}

/// The same for places.
pub fn path(keys: &[(f32, Point)], time: f32) -> Point {
    let along =
        |which: fn(Point) -> f32| curve(&keys.iter().map(|(at, place)| (*at, which(*place))).collect::<Vec<_>>(), time);
    (along(|place| place.0), along(|place| place.1))
}

/// The same for all that a dolphin does. An eye changes at once, when its pose begins.
pub fn poses(keys: &[(f32, Dolphin)], time: f32) -> Dolphin {
    let along =
        |which: fn(&Dolphin) -> f32| curve(&keys.iter().map(|(at, pose)| (*at, which(pose))).collect::<Vec<_>>(), time);
    let now = keys.iter().rfind(|(at, _)| *at <= time).unwrap_or(&keys[0]).1;
    Dolphin {
        at: (along(|pose| pose.at.0), along(|pose| pose.at.1)),
        size: along(|pose| pose.size),
        heading: along(|pose| pose.heading),
        bend: along(|pose| pose.bend),
        tail: along(|pose| pose.tail),
        nod: along(|pose| pose.nod),
        fin: along(|pose| pose.fin),
        mouth: along(|pose| pose.mouth),
        width: along(|pose| pose.width),
        ..now
    }
}

/// From 0 to 1 between two moments.
pub fn part(from: f32, to: f32, time: f32) -> f32 {
    ((time - from) / (to - from)).clamp(0.0, 1.0)
}

/// The same, slowly at both ends.
pub fn eased(from: f32, to: f32, time: f32) -> f32 {
    let part = part(from, to, time);
    part * part * (3.0 - 2.0 * part)
}

/// Where something is that was thrown from one place to another, by the part of its way. `over` is how far it goes over the
/// higher of the two.
pub fn thrown(from: Point, to: Point, over: f32, part: f32) -> Point {
    let top = from.1.min(to.1) - over;
    // How long it goes up and how long it falls is what gravity says.
    let (rises, falls) = ((from.1 - top).max(0.0).sqrt(), (to.1 - top).max(0.0).sqrt());
    let at = part * (rises + falls) - rises;
    (from.0 + (to.0 - from.0) * part, top + at * at)
}

impl Dolphin {
    /// It moves its tail up and down, and its body answers. `force` is in degrees.
    pub fn swims(self, time: f32, per_second: f32, force: f32) -> Self {
        let (sin, cos) = (time * per_second * TAU).sin_cos();
        Self {
            at: (self.at.0, self.at.1 + cos * force / 14.0),
            tail: self.tail + sin * force,
            nod: self.nod - sin * force * 0.2,
            ..self
        }
    }

    pub fn blinks(self, time: f32, at: &[f32]) -> Self {
        let is_shut = at.iter().any(|at| (*at..at + 0.25).contains(&time));
        Self { eye: if is_shut { Eye::Shut } else { self.eye }, ..self }
    }

    /// On whole dots and in steps of two degrees. In between, its edge would tremble instead of moving.
    pub fn settles(self) -> Self {
        self.settles_by(&HOME)
    }

    /// The same, so that this pose stays as it is.
    pub fn settles_by(self, rest: &Self) -> Self {
        let near = |value: f32, rest: f32| ((value - rest) / 2.0).round() * 2.0 + rest;
        Self {
            at: (self.at.0.round(), self.at.1.round()),
            heading: near(self.heading, rest.heading),
            bend: near(self.bend, rest.bend),
            tail: near(self.tail, rest.tail),
            nod: near(self.nod, rest.nod),
            fin: near(self.fin, rest.fin),
            ..self
        }
    }
}
