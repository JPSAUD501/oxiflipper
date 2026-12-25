// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::key::is_even;
use crate::{Cyfral, Key, Metakom};

/// Hears the keys that talk by themselves, Cyfral and Metakom.
///
/// Neither says much that could be checked, so whoever wants to be sure waits for the same key twice. It comes again
/// after 5 ms.
#[derive(Clone, Debug)]
pub struct Decoder {
    /// The pulse before this one.
    last: Option<Pulse>,
    cyfral: CyfralBits,
    metakom: MetakomBits,
}

impl Decoder {
    pub const fn new() -> Self {
        Self { last: None, cyfral: CyfralBits::NEW, metakom: MetakomBits::NEW }
    }
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl oxiflipper_signal::Decoder for Decoder {
    type Found = Key;

    fn feed(&mut self, pulse: Pulse) -> Option<Key> {
        let last = self.last.replace(pulse)?;
        if last.level() == pulse.level() {
            self.reset();
            self.last = Some(pulse);
            return None;
        }
        match pulse.level() {
            Level::High => self.cyfral.feed(last.length(), pulse.length()).map(Key::Cyfral),
            Level::Low => self.metakom.feed(last.length(), pulse.length()).map(Key::Metakom),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

/// Each bit is low first and then high, and is a one when it is high for longer.
#[derive(Clone, Copy, Debug)]
struct CyfralBits {
    /// The last ones, the newest one lowest.
    bits: u64,
    /// How long four of them take together, by the ones so far.
    four: u32,
}

impl CyfralBits {
    const NEW: Self = Self { bits: 0, four: 0 };
    /// A longer bit, in microseconds, is none.
    const LONGEST: u32 = 230;
    /// Both before a key and after it.
    const START: u64 = 0b0001;

    fn feed(&mut self, low: u32, high: u32) -> Option<Cyfral> {
        let length = low + high;
        if length > Self::LONGEST {
            *self = Self::NEW;
            return None;
        }
        // A third more or a quarter less is no bit of the same key. The bits of a Metakom can look like a Cyfral, but cut in
        // this way they are not all as long, and there is always a gap between two rounds in them.
        if length * 3 > self.four || length * 16 < self.four * 3 {
            *self = Self { bits: 0, four: length * 4 };
        }
        self.four = self.four - self.four / 4 + length;
        self.bits = self.bits << 1 | u64::from(high >= low);
        if self.bits & 0xF != Self::START || self.bits >> 36 & 0xF != Self::START {
            return None;
        }
        let number = (1..=8).rev().try_fold(0u16, |number, place| {
            let pair = match self.bits >> (4 * place) & 0xF {
                0b1110 => 3,
                0b1101 => 2,
                0b1011 => 1,
                0b0111 => 0,
                _ => return None,
            };
            Some(number << 2 | pair)
        })?;
        Some(Cyfral(number.to_le_bytes()))
    }
}

/// Each bit is high first and then low. The time that one takes is not known, so it is measured first.
///
/// All of these keep how long ten bits take together.
#[derive(Clone, Copy, Debug)]
enum MetakomBits {
    Measuring {
        ten: u32,
        count: u8,
    },
    /// Waits for the long low pulse that is between two rounds.
    Seeking {
        ten: u32,
        count: u8,
    },
    Reading {
        ten: u32,
        code: u64,
        count: u8,
    },
}

impl MetakomBits {
    const NEW: Self = Self::Measuring { ten: 0, count: 0 };
    /// How many bits may go by without the gap, which is more than there are in a round.
    const PATIENCE: u8 = 40;
    /// Both before a key and after it.
    const START: u64 = 0b010;

    fn feed(&mut self, high: u32, low: u32) -> Option<Metakom> {
        let is_gap = |ten| low.saturating_mul(10) > ten;
        let mut found = None;
        *self = match *self {
            Self::Measuring { ten, count } => {
                let ten = ten.saturating_add(high + low);
                if count == 9 { Self::Seeking { ten, count: 0 } } else { Self::Measuring { ten, count: count + 1 } }
            }
            Self::Seeking { ten, .. } if is_gap(ten) => Self::Reading { ten, code: 0, count: 0 },
            Self::Seeking { count: Self::PATIENCE, .. } => Self::NEW,
            Self::Seeking { ten, count } => Self::Seeking { ten, count: count + 1 },
            Self::Reading { ten, code, count } => {
                let code = code << 1 | u64::from(high.saturating_mul(20) >= ten);
                let count = count + 1;
                let is_right = match count {
                    3 | 38 => code & 0b111 == Self::START,
                    11 | 19 | 27 => is_even(code as u8),
                    35 => is_even(code as u8) && is_gap(ten),
                    _ => true,
                };
                if !is_right {
                    Self::NEW
                } else if count == 38 {
                    found = Some(Metakom(((code >> 3) as u32).to_le_bytes()));
                    // The end of this round is the start of the next one.
                    Self::Reading { ten, code: Self::START, count: 3 }
                } else {
                    Self::Reading { ten, code, count }
                }
            }
        };
        found
    }
}
