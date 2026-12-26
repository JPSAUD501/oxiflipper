// SPDX-License-Identifier: GPL-3.0-only

/// How long one signal of an app is at the most, in milliseconds, and how long an app is on the air without a pause. The
/// firmware's own test of a radio ends after as long. A signal that goes on is what blocks the receivers of others, and no
/// remote needs that.
pub const LONGEST: u64 = 60_000;

/// The time that an app has on the air. It uses it up while it sends, and gets it back at the same pace while it does not.
/// So neither a carrier without an end nor a list of signals without a pause blocks a band for longer than that.
pub(crate) struct Budget {
    used: u64,
    /// Until when `used` is right.
    at: u64,
}

impl Budget {
    pub const fn new() -> Self {
        Self { used: 0, at: 0 }
    }

    /// What is left now. With less than a second no signal begins.
    pub const fn left(&mut self, now: u64) -> Option<u64> {
        self.used = self.used.saturating_sub(now.saturating_sub(self.at));
        self.at = now;
        let left = LONGEST - self.used;
        if left < 1_000 { None } else { Some(left) }
    }

    /// It sent from the last time that somebody asked what is left until now.
    pub fn spend(&mut self, now: u64) {
        self.used = (self.used + now.saturating_sub(self.at)).min(LONGEST);
        self.at = now;
    }
}
