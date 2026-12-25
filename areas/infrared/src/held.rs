// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_infrared::{Decoder, Raw, SILENCE, Signal};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};

use crate::{Found, Heard, keys::Learned};

/// Fewer lengths than this are light from somewhere else, and no remote (Assumed).
const FEWEST: usize = 4;

/// What is learned, as it was heard. A signal that no protocol knows is only its lengths, and one of them may take all
/// the room that there is. So they stay here for the work that sends them, or saves them, and the screen has their
/// place.
pub struct Held {
    decoder: Decoder,
    /// A protocol read what was heard since the last silence.
    is_known: bool,
    /// One signal after the other, and what is heard now after them.
    lengths: [u32; Raw::MOST],
    /// Where each of them ends.
    ends: [u16; Learned::MOST],
    count: usize,
    /// How long the one that is heard now is, also when there is no room for it.
    heard: usize,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            decoder: Decoder::default(),
            is_known: false,
            lengths: [0; Raw::MOST],
            ends: [0; Learned::MOST],
            count: 0,
            heard: 0,
        }
    }
}

impl Held {
    /// The receiver takes the carrier away, so nobody knows which one it was. This is what most remotes have.
    const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

    /// The next thing that the receiver heard, and what it was the end of.
    pub fn hear(&mut self, pulse: Pulse) -> Option<Found> {
        let is_silence = pulse.length() > SILENCE;
        let ended = if is_silence { self.silence() } else { None };
        let found = self.decoder.feed(pulse);
        self.is_known |= found.is_some();
        // A signal begins with light.
        if !is_silence && (self.heard > 0 || pulse.level() == Level::High) {
            let at = self.end(self.count) + self.heard;
            if let Some(free) = self.lengths.get_mut(at) {
                *free = pulse.length();
            }
            self.heard += 1;
        }
        ended.or(found.filter(|found| !found.is_repeat).map(|found| Found::Heard(Heard::Known(found.message))))
    }

    /// Nothing came for [`SILENCE`].
    pub fn silence(&mut self) -> Option<Found> {
        let found = self.decoder.silence();
        let is_known = core::mem::take(&mut self.is_known) || found.is_some();
        let heard = core::mem::take(&mut self.heard);
        if is_known || heard < FEWEST {
            return found.filter(|found| !found.is_repeat).map(|found| Found::Heard(Heard::Known(found.message)));
        }
        if heard > Raw::MOST {
            return Some(Found::TooLong);
        }
        let start = self.end(self.count);
        let Some(new) = self.lengths.get(start..start + heard).filter(|_| self.count < Learned::MOST) else {
            return Some(Found::Full);
        };
        let at = (0..self.count).find(|at| is_like(self.lengths(*at), new)).unwrap_or(self.count);
        if at == self.count {
            self.ends[at] = (start + heard) as u16;
            self.count += 1;
        }
        Some(Found::Heard(Heard::Recorded { at: at as u8, lengths: self.lengths(at).len() as u16 }))
    }

    /// What was learned, as it goes out.
    pub fn signal(&self, heard: Heard) -> Option<Signal<'_>> {
        match heard {
            Heard::Known(message) => Some(Signal::Known(message)),
            Heard::Recorded { at, .. } => {
                let at = usize::from(at);
                let lengths = if at < self.count { self.lengths(at) } else { &[] };
                Raw::new(Self::CARRIER, lengths).map(Signal::Raw)
            }
        }
    }

    /// Where the ones before this one end.
    fn end(&self, at: usize) -> usize {
        at.checked_sub(1).map_or(0, |before| self.ends[before].into())
    }

    fn lengths(&self, at: usize) -> &[u32] {
        &self.lengths[self.end(at)..self.end(at + 1)]
    }
}

/// Whether it is the same key again. No remote and no receiver gives the same lengths twice.
fn is_like(one: &[u32], other: &[u32]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.abs_diff(*other) <= one.max(other) / 4)
}
