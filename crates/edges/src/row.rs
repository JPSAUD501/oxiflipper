// SPDX-License-Identifier: GPL-3.0-only

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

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
/// Less than this for a whole bit would leave little of the core to others. The lamps with the fastest ones take 1.2 µs.
const LEAST_BIT: u32 = PER_MICRO;

impl Is {
    /// Of nanoseconds. None is that a part or a whole bit is too short.
    pub fn bits(zero: [u16; 2], one: [u16; 2]) -> Option<Self> {
        let beats = |time: u16| (u32::from(time) * PER_MICRO + 500) / 1_000;
        let (zero, one) = (zero.map(beats), one.map(beats));
        let is_possible = zero.into_iter().chain(one).all(|beats| beats == 0 || beats >= LEAST)
            && [zero, one].iter().all(|[high, low]| high + low >= LEAST_BIT);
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

    /// Leaves out so many pulses the first time.
    pub const fn from(mut self, pulse: usize) -> Self {
        self.at = pulse;
        self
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

    /// Begins anew when it goes out once more.
    fn again(&mut self) -> bool {
        // One that is only zeros would never end.
        let goes_on = self.more != Some(0) && core::mem::take(&mut self.had_some);
        if goes_on {
            self.more = self.more.map(|more| more - 1);
            self.at = 0;
        }
        goes_on
    }

    /// The same as [`next`](Iterator::next) for up to as many as there is room for in both, which are as long. It takes a
    /// small part of the time, because the timer does not wait. It says how many there were. After fewer than all, `next`
    /// has to do one.
    pub fn many(&mut self, times: &[AtomicU32], pins: &[AtomicU32]) -> usize {
        let mut count = 0;
        while count < times.len() && self.left.is_none() {
            let done = self.run(&times[count..], &pins[count..]);
            self.had_some |= done > 0;
            self.at += done;
            count += done;
            if done == 0 && (self.at < self.pieces() || !self.again()) {
                break;
            }
        }
        count
    }

    /// Until the end of this time, or until one that is not like the others.
    fn run(&self, times: &[AtomicU32], pins: &[AtomicU32]) -> usize {
        let data = self.data.as_ref();
        let [low, high] = self.levels;
        match self.is {
            Is::Pulses => pulses(data.as_chunks().0.get(self.at..).unwrap_or(&[]), self.levels, times, pins),
            Is::Bits { zero, one } => {
                if !self.at.is_multiple_of(2) || zero.into_iter().chain(one).any(|beats| beats == 0) {
                    return 0;
                }
                let of = |[on, off]: [u32; 2]| [Entry { time: on - 1, pin: high }, Entry { time: off - 1, pin: low }];
                bits(data, self.at / 2, &[of(zero), of(one)], times, pins)
            }
        }
    }

    /// How many there are in one time.
    fn pieces(&self) -> usize {
        let bytes = self.data.as_ref().len();
        match self.is {
            Is::Pulses => bytes / 4,
            Is::Bits { .. } => bytes * 16,
        }
    }

    /// What the last pulse leaves the pins at, for a row that is cut short.
    pub fn leaves(&self) -> Option<u32> {
        match self.is {
            Is::Pulses => self.data.as_ref().last().map(|byte| self.levels[usize::from(byte >> 7)]),
            Is::Bits { .. } => Some(self.levels[0]),
        }
    }
}

// Each entry here has to take much less than half a microsecond, which is what half of a bit lasts. Inlined, there would
// not be enough registers for that.

#[inline(never)]
fn pulses(words: &[[u8; 4]], [low, high]: [u32; 2], times: &[AtomicU32], pins: &[AtomicU32]) -> usize {
    let mut count = 0;
    for ((word, time), pin) in words.iter().zip(times).zip(pins) {
        let word = u32::from_le_bytes(*word);
        let length = word & !(1 << 31);
        if length == 0 || length > MOST as u32 / PER_MICRO {
            break;
        }
        time.store(length * PER_MICRO - 1, Relaxed);
        pin.store(if word >> 31 != 0 { high } else { low }, Relaxed);
        count += 1;
    }
    count
}

#[inline(never)]
fn bits(data: &[u8], from: usize, entries: &[[Entry; 2]; 2], times: &[AtomicU32], pins: &[AtomicU32]) -> usize {
    let mut count = 0;
    for (at, (times, pins)) in times.as_chunks().0.iter().zip(pins.as_chunks().0).enumerate() {
        let bit = from + at;
        let Some(byte) = data.get(bit / 8) else { break };
        let ([on, off], [on_time, off_time], [on_pin, off_pin]) =
            (&entries[usize::from(byte << (bit % 8) >> 7)], times, pins);
        on_time.store(on.time, Relaxed);
        off_time.store(off.time, Relaxed);
        on_pin.store(on.pin, Relaxed);
        off_pin.store(off.pin, Relaxed);
        count += 2;
    }
    count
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
                    None if self.again() => continue,
                    None => return None,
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
