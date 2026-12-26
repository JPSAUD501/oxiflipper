// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Entry, PER_MICRO};

/// Pulses, or bits, that somebody gave as a whole, for a timer whose DMA writes how long until the next one and what the
/// pins are from now on. The bytes stay where they are, because there can be thousands of pulses.
#[derive(Debug)]
pub struct Row<D> {
    data: D,
    is: Is,
    /// What brings the pin high, and what brings it low.
    levels: [u32; 2],
    /// How often it goes out after this time. None is without an end.
    more: Option<u16>,
    /// The next pulse, or the next half of a bit.
    at: usize,
    /// What is left of the one before, in beats, with its level. The timer cannot count that far at once.
    left: Option<(u64, u32)>,
    /// Whether this time had anything that takes time.
    had_some: bool,
}

/// What the bytes are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Is {
    /// Four bytes for each, as [`Row::bytes_of`] makes them.
    Pulses,
    /// How many beats the pin is high and then low for a zero, and for a one. The highest bit of a byte goes first.
    Bits { zero: [u32; 2], one: [u32; 2] },
}

/// As long as the timer counts at once. It could count twice as far.
const MOST: u64 = 1 << 31;
/// Less than this between two changes is too short for DMA, which has to write two words meanwhile (Assumed: it takes about
/// a third of that when nobody else has the bus).
const LEAST: u32 = 16;

impl Is {
    /// Of nanoseconds. None is that a part is too short for the timer, or that a whole bit takes no time.
    pub fn bits(zero: [u16; 2], one: [u16; 2]) -> Option<Self> {
        let beats = |time: u16| (u32::from(time) * PER_MICRO + 500) / 1_000;
        let (zero, one) = (zero.map(beats), one.map(beats));
        let is_possible = zero.into_iter().chain(one).all(|beats| beats == 0 || beats >= LEAST)
            && [zero, one].iter().all(|both| both != &[0, 0]);
        is_possible.then_some(Self::Bits { zero, one })
    }
}

impl Row<()> {
    pub fn bytes_of(pulse: Pulse) -> [u8; 4] {
        (pulse.length() | u32::from(pulse.level() == Level::High) << 31).to_le_bytes()
    }
}

impl<D: AsRef<[u8]>> Row<D> {
    /// `high` and `low` are what the pins are told at the two levels.
    pub const fn new(data: D, is: Is, high: u32, low: u32, more: Option<u16>) -> Self {
        Self { data, is, levels: [low, high], more, at: 0, left: None, had_some: false }
    }

    /// The pulse or the half of a bit that comes now, with the level that it has. None is the end of this time.
    fn piece(&mut self) -> Option<(u64, u32)> {
        let data = self.data.as_ref();
        let (beats, is_high) = match self.is {
            Is::Pulses => {
                let word = data.get(self.at * 4..)?.first_chunk()?;
                let word = u32::from_le_bytes(*word);
                (u64::from(word & !(1 << 31)) * u64::from(PER_MICRO), word >> 31 != 0)
            }
            Is::Bits { zero, one } => {
                let (bit, half) = (self.at / 2, self.at % 2);
                let is_one = data.get(bit / 8)? << (bit % 8) & 0x80 != 0;
                (u64::from(if is_one { one[half] } else { zero[half] }), half == 0)
            }
        };
        self.at += 1;
        Some((beats, self.levels[usize::from(is_high)]))
    }

    /// What the last pulse leaves the pins at, for a row that is cut short.
    pub fn leaves(&self) -> Option<u32> {
        match self.is {
            Is::Pulses => self.data.as_ref().last().map(|byte| self.levels[usize::from(byte >> 7)]),
            Is::Bits { .. } => Some(self.levels[0]),
        }
    }
}

impl<D: AsRef<[u8]>> Iterator for Row<D> {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        loop {
            let (beats, pin) = match self.left.take() {
                Some(left) => left,
                None => match self.piece() {
                    Some((0, _)) => continue,
                    Some(piece) => piece,
                    None => {
                        // One that is only zeros would never end.
                        let goes_on = self.more != Some(0) && core::mem::take(&mut self.had_some);
                        if !goes_on {
                            return None;
                        }
                        self.more = self.more.map(|more| more - 1);
                        self.at = 0;
                        continue;
                    }
                },
            };
            self.had_some = true;
            // In halves, so that what is left is never too short.
            let now = if beats > MOST { beats.min(2 * MOST) / 2 } else { beats };
            if beats > now {
                self.left = Some((beats - now, pin));
            }
            return Some(Entry { time: (now - 1) as u32, pin });
        }
    }
}
