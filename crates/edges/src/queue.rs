// SPDX-License-Identifier: GPL-3.0-only

/// Where the writer and the timer are in a ring of entries that DMA plays round and round.
///
/// After the last entry there is always one with the pin at rest, for as long as the timer can count. So a writer that is
/// late leaves a silence, and what was played before is not played again. The same entry ends the signal: the timer goes
/// to it when the last pulse is over, and not before.
#[derive(Debug)]
pub struct Queue {
    length: u32,
    ahead: u32,
    /// How many entries there were in all, without the one at rest, and how many DMA took, with it. They go around.
    written: u32,
    taken: u32,
    /// How many of them are over, and were told by [`over`](Self::over).
    over: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    Playing,
    /// The timer has the entry at rest, or will without fail.
    Late,
    /// The last pulse is over, and the pin is at rest.
    Over,
}

impl Queue {
    /// `ahead` is [`Plan::ahead`](crate::Plan::ahead).
    pub const fn new(length: u32, ahead: u32) -> Self {
        Self { length, ahead, written: 0, taken: 0, over: 0 }
    }

    /// DMA has this many to go until it is around.
    pub const fn follow(&mut self, to_go: u32) {
        let place = self.length.wrapping_sub(to_go) % self.length;
        // It is never as far as a whole round, because it stays at the entry at rest.
        let steps = (place + self.length - self.taken % self.length) % self.length;
        self.taken += steps;
        // A signal can go on for days, and only the difference counts.
        if self.over >= self.length {
            self.taken -= self.length;
            self.written -= self.length;
            self.over -= self.length;
        }
    }

    /// Where the time of the next entry is that the timer is done with, if nobody asked for that one yet. It is still
    /// there until more is written.
    pub const fn over(&mut self) -> Option<usize> {
        if self.over >= self.written || self.over + self.ahead + 1 >= self.taken {
            return None;
        }
        let place = self.over % self.length;
        self.over += 1;
        Some(place as usize)
    }

    /// Where the time of the entry is that comes after those, which is the one that the timer has now. None is there when it
    /// has the entry at rest.
    pub const fn out(&self) -> Option<usize> {
        if self.over < self.written { Some((self.over % self.length) as usize) } else { None }
    }

    pub const fn is_empty(&self) -> bool {
        self.written == 0
    }

    /// How many more entries fit.
    pub const fn room(&self) -> u32 {
        // Apart from the entry at rest, one stays free, so that a full ring is not taken for an empty one.
        (self.taken + self.length).saturating_sub(self.written + 2 + self.ahead)
    }

    /// Where the entry goes that many after the last: its time, and its pin.
    pub const fn place(&self, after: u32) -> (usize, usize) {
        let at = self.written + after;
        ((at % self.length) as usize, ((at + self.ahead) % self.length) as usize)
    }

    /// There are this many more, and the one at rest behind them.
    pub const fn wrote(&mut self, count: u32) {
        self.written += count;
    }

    pub const fn progress(&self) -> Progress {
        if self.taken <= self.written {
            Progress::Playing
        } else if self.taken <= self.written + self.ahead {
            Progress::Late
        } else {
            Progress::Over
        }
    }
}
