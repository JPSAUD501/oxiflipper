// SPDX-License-Identifier: GPL-3.0-only

use crate::{Moment, Trace};

/// Makes pulses of the edges of one pin, and says once when nothing changed for a while.
#[derive(Clone, Copy, Debug)]
pub struct Hearing {
    trace: Trace,
    /// In microseconds.
    silence: u32,
    /// The last edge, or the start.
    last: Moment,
    is_silent: bool,
}

impl Hearing {
    pub const fn new(is_high: bool, now: Moment, silence: u32) -> Self {
        Self { trace: Trace::new(is_high, now), silence, last: now, is_silent: false }
    }

    /// Each stay that ended goes to `ends`, with its level and its microseconds, also the one that was the silence.
    pub fn edge(&mut self, is_high: bool, now: Moment, ends: impl FnMut(bool, u32)) {
        self.trace.edge(is_high, now, ends);
        (self.last, self.is_silent) = (now, false);
    }

    /// Edges were lost, and the pin is like this now. What it does from here on is known again.
    pub const fn begin_anew(&mut self, is_high: bool, now: Moment) {
        *self = Self::new(is_high, now, self.silence);
    }

    /// In how many microseconds it will be silent. None is that it is, and that somebody was told.
    pub const fn silent_in(&self, now: Moment) -> Option<u64> {
        if self.is_silent { None } else { Some((self.silence as u64).saturating_sub(now.since(self.last))) }
    }

    /// Somebody was told that it is silent, and is not told again before there was an edge.
    pub const fn told(&mut self) {
        self.is_silent = true;
    }
}
