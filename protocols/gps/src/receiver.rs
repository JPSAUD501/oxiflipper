// SPDX-License-Identifier: GPL-3.0-only

use crate::sentence::{Position, Sentence, Time};

/// No line that says where we are is longer. The standard allows 82.
const LINE: usize = 120;
/// What is older than this is not true any more, in milliseconds.
const FRESH: u64 = 15_000;

/// Listens to a GPS receiver. The time is in milliseconds, of a clock that never goes back.
pub struct Receiver {
    line: [u8; LINE],
    /// None until a line starts.
    length: Option<usize>,
    position: Option<Kept<Position>>,
    time: Option<Kept<Time>>,
    satellites: Option<Kept<u8>>,
    heard: Option<u64>,
}

#[derive(Clone, Copy)]
struct Kept<T> {
    value: T,
    since: u64,
}

/// What is known now. Each is None when the receiver does not say it, or did not for 15 seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    pub position: Option<Position>,
    pub time: Option<Time>,
    pub satellites: Option<u8>,
}

impl Receiver {
    pub const fn new() -> Self {
        Self { line: [0; LINE], length: None, position: None, time: None, satellites: None, heard: None }
    }

    pub fn feed(&mut self, bytes: &[u8], now: u64) {
        for &byte in bytes {
            match (byte, self.length) {
                (b'\n', Some(length)) => {
                    self.length = None;
                    if let Some(sentence) = Sentence::read(&self.line[..length]) {
                        self.keep(sentence, now);
                    }
                }
                // Every line starts with it, and none has it inside. So a lost end of a line takes only that line.
                (b'$', _) => {
                    self.line[0] = byte;
                    self.length = Some(1);
                }
                (_, Some(length)) => {
                    self.length = self.line.get_mut(length).map(|place| {
                        *place = byte;
                        length + 1
                    });
                }
                (_, None) => {}
            }
        }
    }

    pub fn here(&self, now: u64) -> Here {
        Here {
            position: Kept::fresh(self.position, now),
            time: Kept::fresh(self.time, now),
            satellites: Kept::fresh(self.satellites, now),
        }
    }

    /// When the last good line came, of those that say where we are. With None, the pins or the speed may be wrong.
    pub fn heard_at(&self) -> Option<u64> {
        self.heard
    }

    fn keep(&mut self, sentence: Sentence, now: u64) {
        self.heard = Some(now);
        // A receiver that lost its position says so, and then the last one does not count.
        self.position = sentence.position.map(|value| Kept { value, since: now });
        let kept = sentence.time.map(|value| Kept { value, since: now });
        self.time = kept.or(self.time);
        let kept = sentence.satellites.map(|value| Kept { value, since: now });
        self.satellites = kept.or(self.satellites);
    }
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy> Kept<T> {
    fn fresh(kept: Option<Self>, now: u64) -> Option<T> {
        kept.filter(|kept| now <= kept.since + FRESH).map(|kept| kept.value)
    }
}
