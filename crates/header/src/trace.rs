// SPDX-License-Identifier: GPL-3.0-only

use crate::Moment;

/// What a pin did since somebody listens to it, by its edges.
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    is_high: bool,
    changes: u32,
    /// None when nobody listened for a while, so how long it stays like this cannot be said.
    since: Option<Moment>,
}

impl Trace {
    pub const fn new(is_high: bool, now: Moment) -> Self {
        Self { is_high, changes: 0, since: Some(now) }
    }

    /// There was an edge, and this is the level right after it. A pulse that was over by then looks as if nothing changed,
    /// but it was two edges. Each stay that ended goes to `ends`, with its level and its microseconds.
    pub fn edge(&mut self, is_high: bool, now: Moment, mut ends: impl FnMut(bool, u32)) {
        if let Some(since) = self.since {
            ends(self.is_high, u32::try_from(now.since(since)).unwrap_or(u32::MAX));
        }
        self.changes = self.changes.wrapping_add(1);
        if is_high == self.is_high {
            ends(!is_high, 0);
            self.changes = self.changes.wrapping_add(1);
        }
        (self.is_high, self.since) = (is_high, Some(now));
    }

    /// Nobody listened for a while, and the pin is like this now. What is known of what it did meanwhile is at most one
    /// change.
    pub const fn look(&mut self, is_high: bool) {
        if is_high != self.is_high {
            self.changes = self.changes.wrapping_add(1);
            self.is_high = is_high;
        }
        self.since = None;
    }

    pub const fn changes(&self) -> u32 {
        self.changes
    }
}

/// How long a pin stayed at each level, until somebody takes that. The levels take turns, also when some of them are lost
/// for want of room, so whoever knows the first one knows all.
#[derive(Clone, Copy, Debug)]
pub struct Stays<const ROOM: usize> {
    next: bool,
    stays: [u32; ROOM],
    first: usize,
    count: usize,
}

impl<const ROOM: usize> Stays<ROOM> {
    /// The first one is at this level.
    pub const fn new(is_high: bool) -> Self {
        Self { next: is_high, stays: [0; ROOM], first: 0, count: 0 }
    }

    pub fn add(&mut self, is_high: bool, microseconds: u32) {
        if is_high != self.next || self.count == ROOM {
            return;
        }
        if let Some(place) = self.stays.get_mut((self.first + self.count) % ROOM) {
            *place = microseconds;
            self.count += 1;
            self.next = !is_high;
        }
    }

    /// The oldest ones, and how many.
    pub fn take(&mut self, into: &mut [u32]) -> usize {
        let count = into.len().min(self.count);
        for (place, stay) in into.iter_mut().take(count).enumerate() {
            *stay = self.stays.get((self.first + place) % ROOM).copied().unwrap_or_default();
        }
        self.first = (self.first + count) % ROOM.max(1);
        self.count -= count;
        count
    }
}
