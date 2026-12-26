// SPDX-License-Identifier: GPL-3.0-only

/// The most samples that wait between the app and the speaker.
const WAITING: u32 = 4 * oxiflipper_kit::SAMPLES as u32;

/// Which sample of a stream the person hears right now. The app gives them ahead of time, so it is one from before.
#[derive(Clone, Copy, Debug)]
pub struct Heard {
    /// By the clock of the app.
    began: u32,
    /// Samples in a second.
    rate: u32,
    given: u64,
    /// Samples that the speaker was silent for, because the app was late.
    lost: u64,
}

impl Heard {
    pub const fn new(rate: u32, now: u32) -> Self {
        Self { began: now, rate, given: 0, lost: 0 }
    }

    fn played(&self, now: u32) -> u64 {
        u64::from(now.wrapping_sub(self.began)) * u64::from(self.rate) / 1000
    }

    /// The app gives the speaker this many more.
    pub fn gave(&mut self, count: usize, now: u32) {
        self.lost = self.lost.max(self.played(now).saturating_sub(self.given));
        self.given += count as u64;
    }

    /// How many of the samples that were given are not heard yet.
    pub fn waiting(&self, now: u32) -> u32 {
        let heard = self.played(now).saturating_sub(self.lost);
        u32::try_from(self.given.saturating_sub(heard)).unwrap_or(u32::MAX).min(WAITING)
    }

    /// Whether the person heard all that was given.
    pub fn is_silent(&self, now: u32) -> bool {
        self.waiting(now) == 0
    }
}
