// SPDX-License-Identifier: GPL-3.0-only

use crate::{CYCLE, Waves};

/// Whether the gaps that an app makes in a field lock something of a blank for ever, so that somebody can ask the person
/// before they go out.
///
/// A T5577 locks a block with a bit of the command that writes it, and an EM4305 locks words with a command of its own.
/// What is as long as such a command and is none that is known to do less counts as final too: nobody knows what it does.
/// The times of both are in their data sheets.
#[derive(Clone, Copy, Debug)]
pub struct Gaps {
    t5577: T5577,
    em4305: Em4305,
    locks: bool,
    /// For how long the field is on since the last gap, by the waves that had none.
    on: u32,
}

/// The shortest command that locks something has 38 bits, and a T5577 that was told to takes two with each gap.
const SHORT: u8 = 16;

impl Gaps {
    pub const NEW: Self = Self { t5577: T5577::NEW, em4305: Em4305::NEW, locks: false, on: 0 };

    pub fn feed(&mut self, Waves { on, off, times }: Waves) {
        if off == 0 {
            self.on = self.on.saturating_add(u32::from(on) * u32::from(times));
            return;
        }
        // More of the same one after the other is no command of either chip.
        for _ in 0..times.min(200) {
            let on = core::mem::take(&mut self.on).saturating_add(on.into());
            self.locks |= self.t5577.feed(on, off.into()) | self.em4305.feed(on, off.into());
        }
    }

    /// Whether all that was fed has to be taken for final, when nothing comes after it.
    pub fn are_final(mut self) -> bool {
        self.locks |= self.t5577.end_command() | self.em4305.end_command();
        self.t5577.end_run();
        self.locks || self.t5577.is_unknown && self.em4305.is_unknown
    }
}

/// Counts the time between two gaps: a zero is short, and a one is long.
#[derive(Clone, Copy, Debug)]
struct T5577 {
    bits: u128,
    count: u8,
    /// Whether each of the bits is one.
    is_clear: bool,
    /// The gaps since the field was last on for longer than any bit, and whether they are commands that lock nothing.
    run: u8,
    is_known: bool,
    is_unknown: bool,
}

impl T5577 {
    const NEW: Self = Self { bits: 0, count: 0, is_clear: true, run: 0, is_known: true, is_unknown: false };

    fn feed(&mut self, on: u32, off: u32) -> bool {
        let mut locks = false;
        // From 64 cycles on the chip takes the command for whole.
        if on >= 64 * CYCLE {
            locks = self.end_command();
            if on >= 112 * CYCLE {
                self.end_run();
            } else {
                self.run = self.run.saturating_add(1);
            }
            return locks;
        }
        let bit = match on / CYCLE {
            8..=31 => Some(false),
            48..=63 => Some(true),
            _ => None,
        };
        self.is_clear &= bit.is_some() && off >= 8 * CYCLE;
        self.bits = self.bits << 1 | u128::from(bit == Some(true));
        self.count = self.count.saturating_add(1);
        self.run = self.run.saturating_add(1);
        locks
    }

    /// Whether the bits so far are a command that locks a block.
    fn end_command(&mut self) -> bool {
        let Self { bits, count, is_clear, .. } = *self;
        (self.bits, self.count, self.is_clear) = (0, 0, true);
        let is_page = count > 1 && bits.checked_shr(u32::from(count) - 1) == Some(1);
        // The lock is the bit before the data and the address of three bits.
        let is_write = is_clear && is_page && matches!(count, 38 | 70);
        let locks = is_write && bits >> 35 & 1 == 1;
        // To start again, to ask for a block, and to wake one that waits for its password.
        let is_question = is_clear && (matches!(count, 0 | 2) || is_page && matches!(count, 6 | 34));
        self.is_known &= is_write && !locks || is_question;
        locks
    }

    fn end_run(&mut self) {
        self.is_unknown |= self.run > SHORT && !self.is_known;
        (self.run, self.is_known) = (0, true);
    }
}

/// A zero is a gap, and a one is the time of a bit without one. A longer gap begins each command.
#[derive(Clone, Copy, Debug)]
struct Em4305 {
    bits: u64,
    count: u8,
    gaps: u8,
    is_clear: bool,
    is_unknown: bool,
}

impl Em4305 {
    const NEW: Self = Self { bits: 0, count: 0, gaps: 0, is_clear: false, is_unknown: false };

    fn feed(&mut self, on: u32, off: u32) -> bool {
        if off >= 40 * CYCLE {
            let locks = self.end_command();
            self.is_clear = true;
            return locks;
        }
        // After a gap the field is on for 18 cycles before the next bit, which has 32.
        let time = (on / CYCLE).saturating_sub(16);
        let (ones, rest) = (time / 32, time % 32);
        self.is_clear &= on >= 16 * CYCLE && rest <= 4 && off >= 8 * CYCLE && ones < 32;
        if self.is_clear {
            self.bits = ((self.bits << ones) | ((1 << ones) - 1)) << 1;
            self.count = self.count.saturating_add(ones as u8 + 1);
        }
        self.gaps = self.gaps.saturating_add(1);
        false
    }

    /// Whether the bits so far are the command that protects words.
    fn end_command(&mut self) -> bool {
        const LOGIN: u64 = 0b0_0011;
        const WRITE: u64 = 0b0_0101;
        const PROTECT: u64 = 0b0_1100;

        let Self { bits, count, gaps, is_clear, .. } = *self;
        (self.bits, self.count, self.gaps, self.is_clear) = (0, 0, 0, false);
        // All have the command first, and both a word and a password take 45 bits.
        let command = if count >= 5 { bits.checked_shr(u32::from(count) - 5) } else { None };
        let locks = is_clear && command == Some(PROTECT) && count == 50;
        let is_known = is_clear && matches!((command, count), (Some(LOGIN), 50) | (Some(WRITE), 57));
        self.is_unknown |= gaps > SHORT && !is_known && !locks;
        locks
    }
}
