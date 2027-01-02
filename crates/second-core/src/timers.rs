// SPDX-License-Identifier: GPL-3.0-only

/// What the host waits for, each for a time of its own. While one of the first two runs, nothing else has to be looked at.
#[derive(Clone, Copy)]
pub(crate) enum Timer {
    /// The second core owes an answer.
    Answer,
    /// It has no memory left.
    Memory,
    /// How long others find the device fast, or how long it stays hidden.
    Seen,
    /// The other side does not have what was sent.
    Outgoing,
    /// Everything ends.
    Left,
    Strength,
}

/// Until when each of them runs, in milliseconds, which go round. So one that is over has to be [dropped](Self::pass)
/// before half of a round went by.
pub(crate) struct Timers {
    until: [u32; 6],
    /// A bit for each one that runs.
    running: u8,
}

const FIRST: u8 = 1 << Timer::Answer as u8 | 1 << Timer::Memory as u8;

impl Timers {
    pub const fn new() -> Self {
        Self { until: [0; _], running: 0 }
    }

    pub const fn start(&mut self, timer: Timer, until: u32) {
        self.until[timer as usize] = until;
        self.running |= 1 << timer as u8;
    }

    pub const fn stop(&mut self, timer: Timer) {
        self.running &= !(1 << timer as u8);
    }

    pub const fn runs(&self, timer: Timer) -> bool {
        self.running & 1 << timer as u8 != 0
    }

    /// Whether it does not run, or not any more.
    pub const fn is_over(&self, timer: Timer, now: u32) -> bool {
        !self.runs(timer) || now.wrapping_sub(self.until[timer as usize]).cast_signed() >= 0
    }

    /// Stops those that are over.
    pub fn pass(&mut self, now: u32) {
        for (timer, until) in self.until.iter().enumerate() {
            if now.wrapping_sub(*until).cast_signed() >= 0 {
                self.running &= !(1 << timer);
            }
        }
    }

    /// When the first is over.
    pub fn first(&self) -> Option<u32> {
        let counts = if self.running & FIRST == 0 { self.running } else { self.running & FIRST };
        let those = self.until.iter().enumerate().filter(|(timer, _)| counts & 1 << timer != 0);
        those.map(|(_, until)| *until).reduce(|a, b| if a.wrapping_sub(b).cast_signed() < 0 { a } else { b })
    }
}
