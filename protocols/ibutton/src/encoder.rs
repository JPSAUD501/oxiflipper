// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Cyfral, Metakom};

/// One round of what a key of Cyfral or Metakom says. The key says it for as long as it is held, so
/// [`again`](oxiflipper_signal::Encoder::again) is the same round once more, with nothing in between.
#[derive(Clone, Copy, Debug)]
pub struct Encoder {
    /// From the highest one on.
    bits: u64,
    count: u8,
    /// The level at which a bit starts.
    first: Level,
    /// A low pulse as long as a bit goes ahead, and says where the round starts.
    has_gap: bool,
    /// Counts the halves of the bits, after the gap.
    at: u8,
}

/// Every bit is as long as this, and is high for a third or for two thirds of it.
///
/// Upstream has it to a quarter of a microsecond: 41.25 and 82.5 us, of which these are the nearest that add up.
const SHORT: u32 = 41;
const LONG: u32 = 83;
const GAP: u32 = 125;

impl Cyfral {
    /// A start, and then four bits for each two of the key, the highest ones first. One of the four is a zero, and its
    /// place says the two.
    pub fn encoder(self) -> Encoder {
        let number = u16::from_le_bytes(self.0);
        let bits = (0..8).rev().fold(1, |bits, pair| {
            let zero = number >> (2 * pair) & 3;
            bits << 4 | u64::from(0b1111u16 ^ 1 << (3 - zero))
        });
        Encoder::new(bits, 36, Level::Low, false)
    }
}

impl Metakom {
    /// The start is 010. The last byte of the key goes first, from its highest bit on.
    pub fn encoder(self) -> Encoder {
        Encoder::new(0b010 << 32 | u64::from(u32::from_le_bytes(self.0)), 35, Level::High, true)
    }
}

impl Encoder {
    const fn new(bits: u64, count: u8, first: Level, has_gap: bool) -> Self {
        Self { bits: bits << (64 - count), count, first, has_gap, at: 0 }.rewound()
    }

    const fn rewound(mut self) -> Self {
        self.at = if self.has_gap { 0 } else { 1 };
        self
    }
}

impl Iterator for Encoder {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let at = self.at;
        if at > 2 * self.count {
            return None;
        }
        self.at += 1;
        let Some(half) = at.checked_sub(1) else { return Some(Pulse::low(GAP)) };
        let level = if half % 2 == 0 { self.first } else { !self.first };
        let is_one = self.bits << (half / 2) >> 63 == 1;
        Some(Pulse::new(level, if is_one == (level == Level::High) { LONG } else { SHORT }))
    }
}

impl oxiflipper_signal::Encoder for Encoder {
    fn again(&mut self) {
        *self = self.rewound();
    }
}
