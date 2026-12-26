// SPDX-License-Identifier: GPL-3.0-only

//! What the device says beside what its screens say: what a key did, a cable that comes, the start. What a key did is
//! read from the picture before it and the one after, so no screen does anything for it.

use oxiflipper_design::{Cue, Feel, Key, Pattern, Signal, Takes, Touch};
use oxiflipper_protocol::oxi::Effect;

use super::{Scene, Shell};
use crate::app::{App, Change};

/// What was there before a key.
pub(super) struct Before {
    feel: Feel,
    is_locked: bool,
    has_panel: bool,
    /// OK has something to do here once it was held.
    takes_held: bool,
}

/// Whether power comes from outside, and whether the battery takes it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Power {
    has_cable: bool,
    is_charging: bool,
}

impl<A: App> Shell<A> {
    /// What the light says now, and since when. What insists begins again with each round, and so do its vibration, its
    /// tones and the light of the display.
    pub fn says_now(&self) -> Option<(Pattern, u32)> {
        let age = |since: u32| self.now.wrapping_sub(since);
        if let Some(once) = self.once.filter(|(pattern, since)| age(*since) < pattern.length()) {
            return Some(once);
        }
        // It never says that something is sent when nothing may be.
        let is_over = |pattern: &Pattern| self.is_stopping() && *pattern == Signal::Sending.pattern();
        let (pattern, since) = self.saying.filter(|(pattern, _)| !is_over(pattern))?;
        let round = if pattern.insists { age(since) / pattern.length().max(1) * pattern.length() } else { 0 };
        Some((pattern, since.wrapping_add(round)))
    }

    /// Says this as it begins, unless there is something to say that matters more.
    pub(super) fn cue(&mut self, cue: Cue) {
        let mut pattern = cue.pattern();
        if cue.is_of_key() {
            if !self.settings.speaker.keys {
                pattern.tones = &[];
            }
            if !self.settings.vibration.ticks {
                pattern.vibration = &[];
            }
            if pattern.tones.is_empty() && pattern.vibration.is_empty() {
                return;
            }
        }
        if pattern.length() != 0 {
            self.once = Some((pattern, self.now));
        }
        self.started = Some(pattern);
    }

    pub(super) fn before_key(&self) -> Before {
        let shown = self.shown.as_ref();
        Before {
            feel: shown.map(|shown| shown.feel()).unwrap_or_default(),
            is_locked: self.is_locked(),
            has_panel: self.panel.is_some(),
            takes_held: shown.is_some_and(|shown| shown.takes() == Some(Takes::Hold) || shown.held().is_some()),
        }
    }

    /// The person did this with a key, and it is done.
    pub(super) fn feel(&mut self, touch: Touch, before: &Before, change: Change) {
        if self.locked.as_ref().is_some_and(|locked| locked.refused() == Some(self.now)) {
            return self.cue(Cue::Wrong);
        }
        // What the screen that came has to say is more than how it came.
        if self.started.is_some() || matches!(self.scene, Some((Scene::Off, _))) {
            return;
        }
        self.catch_up();
        let Some(did) = self.what_it_did(touch, before, change) else { return };
        let is_held = match touch {
            Touch::Hold(Key::Back) => true,
            Touch::Hold(Key::Ok) => before.takes_held,
            _ => false,
        };
        self.cue(if is_held { Cue::Held } else { did });
    }

    fn what_it_did(&self, touch: Touch, before: &Before, change: Change) -> Option<Cue> {
        let has_locked = self.is_locked() && !before.is_locked;
        if has_locked || self.is_locked() != before.is_locked || self.panel.is_some() != before.has_panel {
            return Some(if has_locked || touch == Touch::Press(Key::Back) { Cue::Back } else { Cue::Open });
        }
        match change {
            Change::Opened => return Some(Cue::Open),
            Change::Returned => return Some(Cue::Back),
            _ => {}
        }
        let (was, is) = (before.feel, self.shown.as_ref()?.feel());
        if let Some((was, is)) = was.at.zip(is.at).filter(|(was, is)| was != is) {
            return Some(if is.is_end_from(was) { Cue::End } else { Cue::Choice });
        }
        if let Some((_, is_on)) = was.switch.zip(is.switch).filter(|(was, is)| was != is) {
            return Some(if is_on { Cue::SwitchedOn } else { Cue::SwitchedOff });
        }
        if was.typed != is.typed {
            return Some(Cue::Typed);
        }
        let is_arrow = matches!(touch, Touch::Press(key) | Touch::Repeat(key) if !matches!(key, Key::Ok | Key::Back));
        (change == Change::Moved || is_arrow && was.values != is.values).then_some(Cue::Choice)
    }

    /// A work is over, and its screen says that it went well. What went out sounds other than what came in.
    pub(super) fn tell_apart(&mut self, effect: Effect) {
        let cue = match effect {
            Effect::Sends => Cue::Sent,
            Effect::Reads | Effect::Listens => Cue::Read,
            _ => return,
        };
        let done = Signal::Done.pattern();
        if self.started == Some(done) {
            let Pattern { vibration, tones, .. } = cue.pattern();
            self.started = Some(Pattern { vibration, tones, ..done });
        }
    }

    /// The cable came, or the battery began to fill.
    pub(super) fn feel_power(&mut self) {
        let Some(condition) = &self.condition else { return };
        let now = Power { has_cable: condition.has_cable, is_charging: condition.charging };
        let Some(before) = self.power.replace(now).filter(|before| *before != now) else { return };
        // The start and the end have their own.
        if self.started.is_some() || self.scene.is_some() {
            return;
        }
        if now.is_charging && !before.is_charging {
            self.cue(Cue::Charging);
        } else if now.has_cable && !before.has_cable {
            self.cue(Cue::CableIn);
        }
    }
}
