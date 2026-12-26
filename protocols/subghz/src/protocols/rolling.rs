// SPDX-License-Identifier: GPL-3.0-only

//! What several of the rolling codes that have a cipher of their own do in the same way.

use oxiflipper_signal::{Level, Manchester, Pulse, Width};

use super::Bits;
use crate::Key;
use crate::sender::Find;

/// The bits of a code while they come, for one that has more than [`Bits`] can hold.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct LongBits {
    high: u32,
    low: u32,
    before: u16,
    count: u8,
}

impl LongBits {
    /// The first ones are lost when there are more than 80, and still count.
    pub fn push(&mut self, bit: bool) {
        self.before = self.before << 1 | (self.high >> 31) as u16;
        self.high = self.high << 1 | self.low >> 31;
        self.low = self.low << 1 | u32::from(bit);
        self.count = self.count.saturating_add(1);
    }

    pub const fn count(self) -> u8 {
        self.count
    }

    /// The last 64.
    pub const fn number(self) -> u64 {
        (self.high as u64) << 32 | self.low as u64
    }

    /// Those before the last 64.
    pub const fn before(self) -> u64 {
        self.before as u64
    }
}

/// How long the pulses are in a protocol that has only short ones and others that are twice as long.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lengths {
    pub half: u32,
    pub tolerance: u32,
    /// The shortest pulse that can end a code.
    pub end: u32,
}

impl Lengths {
    pub fn width(&self, pulse: Pulse) -> Option<Width> {
        if pulse.is_near(self.half, self.tolerance) {
            Some(Width::Half)
        } else if pulse.is_near(self.half * 2, self.tolerance) {
            Some(Width::Whole)
        } else {
            None
        }
    }
}

/// Reads a code where each bit is one half low and one half high, and a 1 is low first.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Halves {
    /// None while it waits for its protocol to find a start.
    step: Option<Manchester>,
    pub bits: LongBits,
}

impl Halves {
    const SPOILED: u8 = Bits::SPOILED.count();

    pub fn from(step: Manchester) -> Self {
        Self { step: Some(step), ..Self::default() }
    }

    pub const fn is_reading(&self) -> bool {
        self.step.is_some()
    }

    /// Whether the pulses did not fit any bits, or go on without an end.
    pub const fn is_spoiled(&self) -> bool {
        self.bits.count == Self::SPOILED
    }

    /// The bits, however many they are, when this pulse is the silence after them. With that, and with a pulse that no
    /// code has, it waits again.
    pub fn hear(&mut self, pulse: Pulse, lengths: &Lengths) -> Option<LongBits> {
        let step = self.step.as_mut()?;
        let Some(width) = lengths.width(pulse) else {
            let bits = core::mem::take(self).bits;
            return (pulse.level() == Level::Low && pulse.length() >= lengths.end).then_some(bits);
        };
        match step.feed(pulse.level(), width) {
            Ok(Some(first)) => self.bits.push(first == Level::Low),
            Ok(None) => {}
            Err(_) => self.bits.count = Self::SPOILED,
        }
        None
    }
}

/// One code of these halves and the silence after it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sent {
    pub bits: u32,
    pub half: u32,
    /// The level that a 1 starts with.
    pub one: Level,
    pub silence: u32,
}

impl Sent {
    pub const fn pulses(&self) -> u32 {
        self.bits * 2 + 1
    }

    pub fn pulse(&self, key: u64, at: u32) -> Option<Pulse> {
        // The last half joins the silence when it is low, and upstream does not make the silence longer for it.
        let is_low_last = (key & 1 == 1) == (self.one == Level::High);
        let silence = if is_low_last { self.silence - self.half } else { self.silence };
        let mut find = Find(at);
        find.halves(key, self.bits, self.half, self.one).or_else(|| find.pulses(&[Pulse::low(silence)]))
    }
}

/// Whether a high pulse and the low one after it are a short and a long one, or a long and a short one. Each length has
/// its tolerance.
pub(crate) fn is_short_first(high: u32, low: Pulse, short: (u32, u32), long: (u32, u32)) -> Option<bool> {
    let high = Pulse::high(high);
    let is = |pulse: Pulse, (length, tolerance)| pulse.is_near(length, tolerance);
    if is(high, short) && is(low, long) {
        Some(true)
    } else if is(high, long) && is(low, short) {
        Some(false)
    } else {
        None
    }
}

/// Up, Down, Left and Right have a button of their own, and stand for `other` when that is the one that was saved. None
/// for a button that no remote of this protocol is known to have.
pub(crate) fn other_button(saved: u8, key: Key, own: &[u8], other: u8) -> Option<u8> {
    let at = match key {
        Key::Ok => return Some(saved),
        Key::Up => 0,
        Key::Down => 1,
        Key::Left => 2,
        Key::Right => 3,
    };
    let button = *own.get(at)?;
    let is_known = saved == other || own.contains(&saved);
    is_known.then_some(if button == saved { other } else { button })
}

/// The checksum that chips call CRC-8, from the highest bit on.
pub(crate) fn crc8(start: u8, polynomial: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |crc, byte| {
        (0..8).fold(crc ^ byte, |crc, _| if crc & 0x80 == 0 { crc << 1 } else { crc << 1 ^ polynomial })
    })
}
