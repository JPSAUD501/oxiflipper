// SPDX-License-Identifier: GPL-3.0-only

use crate::pulses::is_odd;
use crate::registers::DebugId;
use crate::swd::Request;

/// The numbers on the header of the eight pins that a [`Finder`] tries, in the order of its bits: C0, C1, C3, B2, B3, A4,
/// A6 and A7.
pub const HEADER: [u8; 8] = [16, 15, 7, 6, 5, 4, 3, 2];

/// What wakes up SWD on any chip and asks for its [`DebugId`], for every pin that may be the data line. It leaves JTAG,
/// begins anew, and ends with the request. The lowest bit of the first byte is the first one.
pub const KNOCK: [u8; KNOCKS / 8] = {
    let mut bytes = [0xFF; KNOCKS / 8];
    // As in `swd::FROM_JTAG`, between two times 56 pulses with the line high.
    bytes[7] = 0x9E;
    bytes[8] = 0xE7;
    bytes[16] = 0;
    bytes[17] = Request::read_debug(crate::debug::ID).header();
    bytes
};

/// How many pulses [`KNOCK`] takes.
pub const KNOCKS: usize = 144;

/// How many pulses the pins are looked at for after that: three for the answer, 32 for the word and one for its parity.
/// Before them there is one more pulse, in which the line goes from us to the chip.
pub const LISTENED: usize = 36;

/// Which pins are the clock, by turns, so that any two pins are clock and data to each other in one of them.
const TURNS: [u8; 6] = [0b1010_1010, 0b0101_0101, 0b1100_1100, 0b0011_0011, 0b1111_0000, 0b0000_1111];

/// How long a chip counts as there after it answered, in milliseconds.
const STAYS: u32 = 3000;

/// Finds which two of eight pins touch the clock and the data line of a chip.
///
/// The app asks for a [`Try`], drives [`KNOCK`] on all of its data pins with all of its clocks at once, and gives back
/// what the pins had. A person who looks for the right pads with two needles hears it at once: all turns together take
/// 1086 pulses. Once a chip is found, it is asked again and again, and is gone when it stays silent.
#[derive(Clone, Debug)]
pub struct Finder {
    turn: usize,
    trying: Try,
    /// Which pins can still be what.
    clocks: u8,
    data: u8,
    found: Option<(DebugId, u32)>,
}

/// A bit for each pin of [`HEADER`]. The pins that are in neither are let go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Try {
    pub clocks: u8,
    /// They pull the line low and let it go, never push it high, because one of them may touch something else.
    pub data: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub id: DebugId,
    /// The place of the pin in [`HEADER`].
    pub data: u8,
    /// Nothing while more than one pin can be it, which takes two or three more tries.
    pub clock: Option<u8>,
}

impl Default for Finder {
    fn default() -> Self {
        Self::new()
    }
}

impl Finder {
    pub const fn new() -> Self {
        Self { turn: 0, trying: Try { clocks: 0, data: 0 }, clocks: !0, data: !0, found: None }
    }

    /// The next one. `now` is in milliseconds, from a clock that goes round.
    pub fn next_try(&mut self, now: u32) -> Try {
        if self.found.is_some_and(|(_, seen)| now.wrapping_sub(seen) > STAYS) {
            *self = Self { turn: self.turn, ..Self::new() };
        }
        self.trying = if self.clocks.count_ones() == 1 {
            Try { clocks: self.clocks, data: self.data }
        } else {
            let turn = loop {
                let turn = TURNS[self.turn] & self.clocks;
                self.turn = (self.turn + 1) % TURNS.len();
                if turn != 0 {
                    break turn;
                }
            };
            // The turn that found the data line does not count it as a clock later.
            let clocks = if self.found.is_some() { turn & !self.data } else { turn };
            Try { clocks, data: self.data & !clocks }
        };
        self.trying
    }

    /// What the pins had in each of the pulses, with a bit for each pin.
    pub fn heard(&mut self, now: u32, pins: &[u8; LISTENED]) -> Option<Found> {
        for pin in (0..8).filter(|pin| self.trying.data >> pin & 1 == 1) {
            let bits = pins.iter().rev().fold(0u64, |bits, pulse| bits << 1 | u64::from(pulse >> pin & 1));
            let id = DebugId((bits >> 3) as u32);
            if bits & 7 == 1 && id.is_real() && (bits >> 35 == 1) == is_odd(id.0) {
                self.data = 1 << pin;
                self.clocks &= self.trying.clocks;
                self.found = Some((id, now));
                break;
            }
        }
        self.found()
    }

    /// What is there.
    pub fn found(&self) -> Option<Found> {
        let (id, _) = self.found?;
        let clock = (self.clocks.count_ones() == 1).then(|| self.clocks.trailing_zeros() as u8);
        Some(Found { id, data: self.data.trailing_zeros() as u8, clock })
    }
}
