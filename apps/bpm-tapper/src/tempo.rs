// SPDX-License-Identifier: GPL-3.0-only

/// As many gaps as Momentum's app takes the average of.
const GAPS: usize = 8;
/// A gap that is this long, and as long as several beats, is a rest: what comes after it is counted anew.
const REST: u32 = 3_000;
const BEATS_OF_REST: u32 = 3;
/// After a single tap nothing says how long a beat is.
const FIRST_REST: u32 = 10_000;
/// What the large digits have room for, in hundredths.
const MOST: u64 = 999_999;

/// How fast somebody taps: the average of the last gaps between their taps.
#[derive(Default)]
pub struct Tempo {
    taps: u32,
    last: Option<u32>,
    /// In milliseconds. The oldest one is at `next` once they are all there.
    gaps: [u32; GAPS],
    count: usize,
    next: usize,
}

/// Beats per minute, in hundredths.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bpm(pub u32);

impl Tempo {
    /// `now` is in milliseconds, from a clock that goes round.
    pub fn tap(&mut self, now: u32) {
        let gap = self.last.map(|last| now.wrapping_sub(last));
        // Two keys that go down as one are one tap.
        if gap == Some(0) {
            return;
        }
        if gap.is_some_and(|gap| gap > self.longest()) {
            *self = Self::default();
        } else if let Some(gap) = gap {
            self.gaps[self.next] = gap;
            self.next = (self.next + 1) % GAPS;
            self.count = (self.count + 1).min(GAPS);
        }
        self.taps += 1;
        self.last = Some(now);
    }

    fn longest(&self) -> u32 {
        match self.count as u32 {
            0 => FIRST_REST,
            count => (self.sum() / count * BEATS_OF_REST).max(REST),
        }
    }

    fn sum(&self) -> u32 {
        self.gaps[..self.count].iter().sum()
    }

    pub const fn taps(&self) -> u32 {
        self.taps
    }

    /// How many gaps the average has.
    pub const fn gaps(&self) -> usize {
        self.count
    }

    /// The last one, in milliseconds.
    pub fn gap(&self) -> Option<u32> {
        (self.count > 0).then(|| self.gaps[(self.next + GAPS - 1) % GAPS])
    }

    /// None is that there are fewer than two taps.
    pub fn bpm(&self) -> Option<Bpm> {
        self.times(1, 1)
    }

    /// For who tapped every second beat.
    pub fn double(&self) -> Option<Bpm> {
        self.times(2, 1)
    }

    /// For who tapped twice on each beat.
    pub fn half(&self) -> Option<Bpm> {
        self.times(1, 2)
    }

    fn times(&self, times: u64, parts: u64) -> Option<Bpm> {
        let sum = u64::from(self.sum()) * parts;
        let hundredths = |count| (60_000 * 100 * count * times + sum / 2) / sum;
        (self.count > 0).then(|| Bpm(hundredths(self.count as u64).min(MOST) as u32))
    }
}
