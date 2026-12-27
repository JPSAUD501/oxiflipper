// SPDX-License-Identifier: GPL-3.0-only

/// How much of a signal is still to go out, so that whoever has more of it is asked in time, and not long before.
///
/// Entries that are over count by what the timer took. Only the one that is out now counts by our clock, because a reader
/// of cards has a clock of its own, and a card can talk to it for hours. When the reader goes away, its clock stands still
/// and ours does not, so the entry that is out never counts for more than all of it. All times are in beats, and `now`
/// never goes around.
#[derive(Debug)]
pub struct Left {
    /// All entries that are not over.
    beats: u64,
    /// The one that was written last.
    last: u64,
    ahead: u32,
    /// How long the one that is out now is, and when it began.
    out: u64,
    began: u64,
    seen: u64,
}

impl Left {
    /// `ahead` is [`Plan::ahead`](crate::Plan::ahead).
    pub const fn new(ahead: u32) -> Self {
        Self { beats: 0, last: 0, ahead, out: 0, began: 0, seen: 0 }
    }

    pub const fn start(&mut self, now: u64) {
        (self.began, self.seen) = (now, now);
    }

    pub const fn wrote(&mut self, entry: u64) {
        self.beats += entry;
        self.last = entry;
    }

    /// These are over by now, the oldest first. [`is_at`](Self::is_at) says which one comes after them.
    pub fn follow(&mut self, now: u64, over: impl Iterator<Item = u64>) {
        let mut is_new = false;
        for entry in over {
            self.beats = self.beats.saturating_sub(entry);
            self.began += entry;
            is_new = true;
        }
        if is_new {
            // It began after the last look, whatever our clock says.
            self.began = self.began.max(self.seen).min(now);
        }
        self.seen = now;
    }

    /// The entry that is out now is this long.
    pub const fn is_at(&mut self, entry: u64) {
        self.out = entry;
    }

    /// Until the last entry is over.
    pub const fn until_over(&self) -> u64 {
        let since = self.seen.saturating_sub(self.began);
        self.beats.saturating_sub(if since < self.out { since } else { self.out })
    }

    /// Until it is too late to go on. A timer that takes the time of an entry ahead has to know the next one when the last
    /// one begins.
    pub const fn until_late(&self) -> u64 {
        if self.ahead == 0 { self.until_over() } else { self.until_over().saturating_sub(self.last) }
    }
}
