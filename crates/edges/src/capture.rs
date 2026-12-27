// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

/// What comes from a pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    Pulse(Pulse),
    /// Low for so long that nothing more belongs to this signal. It is said once, and the low pulse still comes whole
    /// when it ends.
    Silence,
    /// The reader was too slow, and pulses are gone. What comes next does not follow what came before, and the first pulse
    /// is a whole one again. If no edge comes for as long as a silence is, that is one too, so whoever waits for a new
    /// signal does not miss the next.
    Lost,
}

const PLACES: usize = 32;

/// Times that were taken out of the ring that DMA fills, and wait for the ones of the other level.
#[derive(Debug)]
pub struct Inbox {
    times: [u32; PLACES],
    first: usize,
    end: usize,
}

impl Inbox {
    const fn new() -> Self {
        Self { times: [0; PLACES], first: 0, end: 0 }
    }

    pub const fn is_empty(&self) -> bool {
        self.first == self.end
    }

    /// Where the next times go. [`came`](Self::came) says how many there were.
    pub fn space(&mut self) -> &mut [u32] {
        self.times.copy_within(self.first..self.end, 0);
        self.end -= self.first;
        self.first = 0;
        &mut self.times[self.end..]
    }

    pub fn came(&mut self, count: usize) {
        self.end = (self.end + count).min(PLACES);
    }

    fn peek(&self) -> Option<u32> {
        self.times[self.first..self.end].first().copied()
    }
}

/// The start of a level.
#[derive(Clone, Copy, Debug)]
struct Edge {
    level: Level,
    at: u32,
}

/// Puts the times at which a pin rose and those at which it fell in one row, and makes pulses of them.
///
/// All times are in microseconds, of a counter that goes around after 71 minutes. Two edges in the same microsecond are
/// none. If one of two edges is missing, because they were closer than the timer can take them, so is the other: the
/// level between them was too short to be one.
#[derive(Debug)]
pub struct Edges {
    /// When the pin went high.
    pub rose: Inbox,
    pub fell: Inbox,
    /// The level that lasts, unless nobody knows since when.
    lasts: Option<Edge>,
    /// It ended that one, if it lasts itself.
    next: Option<Edge>,
    is_silent: bool,
    /// When edges were lost, while none came since and no silence was said.
    lost_at: Option<u32>,
}

impl Edges {
    #[expect(clippy::new_without_default, reason = "there is no other place that would want one")]
    pub const fn new() -> Self {
        Self { rose: Inbox::new(), fell: Inbox::new(), lasts: None, next: None, is_silent: false, lost_at: None }
    }

    /// Whether there may be edges that it does not have. It has to have all of them up to some moment before
    /// [`next`](Self::next) is asked about that moment.
    pub const fn is_hungry(&self) -> bool {
        self.rose.is_empty() || self.fell.is_empty()
    }

    /// The next pulse that was over by `until`.
    pub fn next(&mut self, until: u32) -> Option<Pulse> {
        loop {
            let after = self.head(until);
            let Some(next) = self.next else {
                self.next = Some(after?);
                continue;
            };
            let pulse = match after {
                Some(after) if after.at == next.at => {
                    self.next = None;
                    None
                }
                Some(after) => {
                    self.next = Some(after);
                    self.begin(next)
                }
                None if next.at == until => return None,
                None => {
                    self.next = None;
                    self.begin(next)
                }
            };
            if pulse.is_some() {
                return pulse;
            }
        }
    }

    /// Whether the pin has been low for `patience` by now, or has not moved for as long since edges were lost. True once
    /// for each time.
    pub fn is_silence(&mut self, until: u32, patience: u32) -> bool {
        let Some(lasts) = &mut self.lasts else {
            let is_new = self.next.is_none() && self.lost_at.is_some_and(|lost| until.wrapping_sub(lost) >= patience);
            if is_new {
                self.lost_at = None;
            }
            return is_new;
        };
        let length = until.wrapping_sub(lasts.at);
        // The counter must not go around under a level that never ends. It is as long as a pulse can be then.
        if length > Pulse::LONGEST {
            lasts.at = until.wrapping_sub(Pulse::LONGEST);
        }
        let is_new = !self.is_silent && self.next.is_none() && lasts.level == Level::Low && length >= patience;
        self.is_silent |= is_new;
        is_new
    }

    /// Edges are missing until `now`, so nothing that is known holds any more.
    pub fn lose(&mut self, now: u32) {
        *self = Self { lost_at: Some(now), ..Self::new() };
    }

    fn begin(&mut self, edge: Edge) -> Option<Pulse> {
        self.is_silent = false;
        self.lost_at = None;
        let before = self.lasts.replace(edge)?;
        Some(Pulse::new(before.level, edge.at.wrapping_sub(before.at)))
    }

    /// The first edge that nobody took. One that begins the level that there is already does not count.
    fn head(&mut self, until: u32) -> Option<Edge> {
        // Whatever waits here is younger than half a round of the counter.
        let age = |at: u32| Some(until.wrapping_sub(at)).filter(|age| *age <= u32::MAX / 2);
        loop {
            let level = self.next.or(self.lasts).map_or(Level::Low, |edge| edge.level);
            let is_first = self.next.is_none() && self.lasts.is_none();
            let rose = self.rose.peek().and_then(age);
            let fell = self.fell.peek().and_then(age);
            let (first, age) = match (rose, fell) {
                (None, None) => return None,
                // In the same microsecond, the one that ends the level comes first.
                (Some(rose), Some(fell)) if rose == fell => (!level, rose),
                (Some(rose), fell) if fell.is_none_or(|fell| rose > fell) => (Level::High, rose),
                (_, Some(fell)) => (Level::Low, fell),
                (Some(rose), None) => (Level::High, rose),
            };
            match first {
                Level::High => self.rose.first += 1,
                Level::Low => self.fell.first += 1,
            }
            if first != level || is_first {
                return Some(Edge { level: first, at: until.wrapping_sub(age) });
            }
        }
    }
}
