// SPDX-License-Identifier: GPL-3.0-only

//! How long nobody has to come back to the shell, and from when the next picture counts. A picture goes by the clock: one
//! that nobody had the time to draw is left out, so what moves arrives when it should and is never in slow motion.

use oxiflipper_design::{Pattern, system::CLOSING};
use oxiflipper_protocol::REFUSED_FOR;

use super::{ACTED, LIT, START, Scene, Shell, kept::SETTLED, passing::REST};
use crate::{
    app::{App, End},
    fingers::Fingers,
    settings::Lock,
};

/// How often somebody has to look while a finger is on a key, or was just now, in milliseconds.
const SOON: u32 = 10;

/// How long until this much is over that began `since`.
const fn left(now: u32, since: u32, lasts: u32) -> u32 {
    lasts.saturating_sub(now.wrapping_sub(since))
}

/// From when the next picture counts, after one that is drawn now and that nothing but its time brought, this long after
/// `last`. It is as if this one had come when it should, unless one was left out.
fn counts_from(last: u32, now: u32, every: u32) -> u32 {
    let late = now.wrapping_sub(last).checked_sub(every).filter(|late| *late < every);
    now.wrapping_sub(late.unwrap_or(0))
}

impl<A: App> Shell<A> {
    /// From when the picture counts that is drawn now. Ask before it is, because it goes by the one that is there.
    pub(super) fn drawn_from(&self) -> u32 {
        if self.is_stale { self.now } else { counts_from(self.drawn, self.now, self.period()) }
    }

    /// For how many milliseconds after the last [`Shell::tick`] nothing happens here by itself: no key is down, no picture
    /// is due and the light of the display stays as it is. Whoever comes back then, and as soon as there is a key or
    /// anything else to tell, misses nothing. It is never more than a second.
    pub fn rests_for(&self) -> u32 {
        let is_soon = !self.fingers.is_at_rest() || self.pending.is_some();
        let next = [
            self.next_picture(),
            Some(left(self.now, self.drawn, REST)),
            is_soon.then_some(SOON),
            self.light_changes_in(),
            self.scene_ends_in(),
            self.screen_ends_in(),
            self.guests.ends_in(self.now),
            self.locks_in(),
            self.settings.tries.changes_in(),
            self.stays_for(),
            self.typed_ends_in(),
            self.gives_up_in(),
            self.lent_is_read_in(),
            self.acted.map(|since| left(self.now, since, ACTED)),
            self.refused.map(|since| left(self.now, since, REFUSED_FOR)),
            self.changes.map(|since| left(self.now, since, SETTLED)).filter(|left| *left > 0),
        ];
        // What is over and still there waits for something else.
        let next = next.into_iter().flatten().map(|left| if left == 0 { SOON } else { left });
        if self.is_due() { 0 } else { next.min().unwrap_or(REST) }
    }

    /// The colored light goes by itself, so only its end counts. With what insists the light of the display goes on and
    /// off, and the vibration and the tones come again.
    fn light_changes_in(&self) -> Option<u32> {
        let ends = |(pattern, since): (Pattern, u32)| left(self.now, since, pattern.length());
        let changes = |(pattern, since): (Pattern, u32)| pattern.changes_in(self.now.wrapping_sub(since));
        let insists = self.saying.filter(|(pattern, _)| pattern.insists).and_then(changes);
        let once = self.once.into_iter().chain(self.saying.filter(|(pattern, _)| !pattern.lasts())).map(ends).min();
        let lit = self.lit.map(|since| left(self.now, since, LIT));
        [insists, once, lit].into_iter().flatten().min()
    }

    fn scene_ends_in(&self) -> Option<u32> {
        let (scene, since) = self.scene?;
        Some(left(self.now, since, if scene == Scene::Start { START } else { CLOSING }))
    }

    /// See [`Shell::go_on`] and [`Shell::go_on_locked`].
    fn screen_ends_in(&self) -> Option<u32> {
        if (self.is_covered() || self.guests.is_on()) && !self.works_locked() {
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
    use oxiflipper_design::FRAME;

    use super::*;

    /// Whoever draws has other things to do, and comes late by this much each time, in milliseconds.
    #[test]
    fn pictures_are_evenly_spaced_and_the_late_ones_are_left_out() {
        let mut last = 0;
        let mut draw = |late: [u32; 5]| {
            late.map(|late| {
                let now = last + FRAME + late;
                last = counts_from(last, now, FRAME);
                now
            })
        };
        assert_eq!(draw([0, 5, 1, 9, 0]), [33, 71, 100, 141, 165]);
        // Two were left out, and the next ones are not drawn in a hurry to make up for them.
        assert_eq!(draw([80, 0, 0, 0, 0]), [278, 311, 344, 377, 410]);
    }
}
