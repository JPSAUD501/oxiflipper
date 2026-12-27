// SPDX-License-Identifier: GPL-3.0-only

//! When the next picture is due, and how long nobody has to come back to the shell. A picture goes by the clock: one that
//! nobody had the time to draw is left out, so what moves arrives when it should and is never in slow motion.

use oxiflipper_design::{FRAME, Frame, STEP, system::CLOSING};
use oxiflipper_protocol::REFUSED_FOR;

use super::{ACTED, LIT, START, Scene, Shell, kept::SETTLED};
use crate::{
    app::{App, End},
    fingers::Fingers,
    settings::Lock,
};

/// How often somebody has to look while a finger is on a key, or was just now.
const SOON: u32 = 10;
/// How often a picture on which nothing moves is looked at. It has the time and the battery on it.
const REST: u32 = 1000;
/// For how long a picture that changed and does not say when it does again is looked at every [`STEP`]. A long name rests
/// for a second at each of its lines, which is the longest of all.
const LOOK: u32 = 1500;

/// When the pictures come, in milliseconds.
pub(super) struct Beat {
    /// When the last one was due.
    last: u32,
    /// When it last was another one.
    other: u32,
    /// What it said about the next: see [`Frame::moves`].
    next: Option<u32>,
}

impl Beat {
    pub const fn new() -> Self {
        Self { last: 0, other: 0, next: None }
    }

    /// A picture was drawn now. `is_by_time` is whether nothing but its time brought it. Then the next one is due as if
    /// this one had come when it should, unless one was left out.
    fn follow(&mut self, now: u32, every: u32, is_by_time: bool) {
        let late = now.wrapping_sub(self.last).checked_sub(every).filter(|late| is_by_time && *late < every);
        self.last = now.wrapping_sub(late.unwrap_or(0));
    }
}

/// How long until this much is over that began `since`.
const fn left(now: u32, since: u32, lasts: u32) -> u32 {
    lasts.saturating_sub(now.wrapping_sub(since))
}

impl<A: App> Shell<A> {
    /// How long after the last picture the next one is due.
    fn period(&self) -> u32 {
        let is_filling = self.fingers.keys.is_down();
        if !self.is_awake() && !is_filling && self.scene.is_none() {
            // Nobody sees a step of it in the dark.
            return REST;
        }
        let is_looked_at = is_filling || self.now.wrapping_sub(self.beat.other) < LOOK;
        let every = self.beat.next.unwrap_or(if is_looked_at { STEP } else { REST });
        // What is sent has a time that it has to keep, and a picture has not.
        let least = if self.app.nature().is_sending() { STEP } else { FRAME };
        every.clamp(least, REST)
    }

    pub(super) fn is_picture_due(&self) -> bool {
        self.now.wrapping_sub(self.beat.last) >= self.period()
    }

    /// This was drawn now.
    pub(super) fn follow_picture(&mut self, frame: &Frame) {
        self.beat.follow(self.now, self.period(), !self.is_stale);
        self.beat.next = frame.moves();
        if self.shown.as_ref() != Some(frame) {
            self.beat.other = self.now;
        }
    }

    /// For how many milliseconds after the last [`Shell::tick`] nothing happens here by itself: no key is down, no picture
    /// is due and the light stays as it is. Whoever comes back then, and as soon as there is a key or anything else to
    /// tell, misses nothing. It is never more than a second.
    pub fn rests_for(&self) -> u32 {
        let is_soon = !self.fingers.is_at_rest() || self.pending.is_some() || self.is_blinking();
        let next = [
            Some(left(self.now, self.beat.last, self.period())),
            is_soon.then_some(SOON),
            self.light_changes_in(),
            self.scene_ends_in(),
            self.screen_ends_in(),
            self.guests.ends_in(self.now),
            self.locks_in(),
            self.settings.tries.changes_in(),
            self.stays_for(),
            self.typed_ends_in(),
            self.acted.map(|since| left(self.now, since, ACTED)),
            self.refused.map(|since| left(self.now, since, REFUSED_FOR)),
            self.changes.map(|since| left(self.now, since, SETTLED)).filter(|left| *left > 0),
        ];
        // What is over and still there waits for something else.
        let next = next.into_iter().flatten().map(|left| if left == 0 { SOON } else { left });
        if self.is_due() { 0 } else { next.min().unwrap_or(REST) }
    }

    /// The mark of a held action does after a tap.
    fn is_blinking(&self) -> bool {
        self.tapped.is_some_and(|since| self.now.wrapping_sub(since) < LOOK)
    }

    fn light_changes_in(&self) -> Option<u32> {
        let patterns = [self.once, self.saying].into_iter().flatten();
        let pattern = patterns.filter_map(|(pattern, since)| pattern.changes_in(self.now.wrapping_sub(since))).min();
        let lit = self.lit.map(|since| left(self.now, since, LIT));
        [pattern, lit].into_iter().flatten().min()
    }

    fn scene_ends_in(&self) -> Option<u32> {
        let (scene, since) = self.scene?;
        Some(left(self.now, since, if scene == Scene::Start { START } else { CLOSING }))
    }

    /// See [`Shell::go_on`].
    fn screen_ends_in(&self) -> Option<u32> {
        if self.is_covered() || self.guests.is_on() {
            return None;
        }
        match self.app.nature().end? {
            End::Screen(after) => Some(left(self.now, self.began, after)),
            End::Mark(after) => Some(left(self.now, self.changed, after)),
        }
    }

    fn locks_in(&self) -> Option<u32> {
        if let Some(locked) = &self.locked {
            return locked.closes_in(self.now).filter(|_| self.settings.tries.takes());
        }
        let Lock { after, waits_for_link, .. } = self.settings.lock;
        let after = after.milliseconds().filter(|_| !(waits_for_link && self.is_linked))?;
        Some(after.saturating_sub(self.unused_for()))
    }
}

impl Fingers {
    /// No finger is on a key, nothing waits for its turn, and every key counts.
    fn is_at_rest(&self) -> bool {
        !self.is_any_down() && !self.has_more() && self.keys.is_at_rest() && self.guards.is_at_rest()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever draws has other things to do, and comes late by this much each time, in milliseconds.
    #[test]
    fn pictures_are_evenly_spaced_and_the_late_ones_are_left_out() {
        let mut beat = Beat::new();
        let mut draw = |late: [u32; 5]| {
            late.map(|late| {
                let now = beat.last + FRAME + late;
                beat.follow(now, FRAME, true);
                now
            })
        };
        assert_eq!(draw([0, 5, 1, 9, 0]), [33, 71, 100, 141, 165]);
        // Two were left out, and the next ones are not drawn in a hurry to make up for them.
        assert_eq!(draw([80, 0, 0, 0, 0]), [278, 311, 344, 377, 410]);
    }
}
