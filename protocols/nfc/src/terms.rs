// SPDX-License-Identifier: GPL-3.0-only

use crate::Cycles;

/// How one may talk to a card of ISO14443-4, as the card itself says it: in its [`Ats`](crate::blocks::Ats) when it is of
/// type A, and in what it says of itself when it is of [type B](crate::b::Identity).
///
/// The reader here needs less than what a card offers. It stays at 106 kbit/s and at frames of 256 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Terms {
    /// The longest frame that it takes, with the checksum: up to 4096 bytes, which is more than a
    /// [`Frame`](crate::Frame) holds.
    pub longest: usize,
    /// How long it can take to answer.
    pub wait: Cycles,
    pub rates: Rates,
    /// Whether a block can say which of several cards it is for (CID).
    pub takes_numbers: bool,
    /// Whether a block can say who sends it and which part of the card it is for (NAD).
    pub takes_addresses: bool,
}

/// How fast bits go, in kbit/s.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rate {
    K106,
    K212,
    K424,
    K848,
}

/// The bit rates that a card can do. The one of 106 always works, both ways.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rates(u8);

impl Rates {
    /// The bit that has no meaning yet. With it none of the others has one either.
    const UNKNOWN: u8 = 0x08;
    const SAME: u8 = 0x80;

    /// From the byte that both types have for it. One that does not say anything is a 0.
    pub const fn new(byte: u8) -> Self {
        Self(if byte & Self::UNKNOWN == 0 { byte } else { 0 })
    }

    /// Whether the card can hear at one rate and talk at the other. Some want the same rate both ways.
    pub fn allow(self, to_card: Rate, from_card: Rate) -> bool {
        let has = |bits: u8, rate: Rate| rate == Rate::K106 || bits >> (rate as u8 - 1) & 1 != 0;
        has(self.0, to_card) && has(self.0 >> 4, from_card) && (self.0 & Self::SAME == 0 || to_card == from_card)
    }
}

/// The longest frame, checksum included, for the code that a card or a reader gives. A code that has no meaning yet counts
/// as the last one that has.
pub(crate) const fn longest(code: u8) -> usize {
    match code {
        0..=4 => 16 + 8 * code as usize,
        5 => 64,
        6 => 96,
        7..=11 => 128 << (code - 7),
        _ => 4096,
    }
}

/// How long a card can take to answer when it gives this code. 15 means nothing yet, and counts as 4.
pub(crate) const fn wait(code: u8) -> Cycles {
    Cycles(4096 << if code < 15 { code } else { 4 })
}
