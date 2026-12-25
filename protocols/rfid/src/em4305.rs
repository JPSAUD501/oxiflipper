// SPDX-License-Identifier: GPL-3.0-only

//! Writing to an EM4305 or an EM4205, the blank that is in many cheap tags.
//!
//! Here a short gap in the field is a zero, and time without one is a one. The lengths and the numbers of the first word
//! are those of upstream (`lib/lfrfid/tools/em4305.c`), which has the latter from Proxmark3.

use oxiflipper_signal::Pulse;

use crate::code::{Line, even_parity};
use crate::{CYCLE, Card, Protocol};

/// The word that says how the card sends. Those that it sends come right after it.
const CONFIG: u8 = 4;
/// As many as the longest card that can be written needs.
const DATA: usize = 4;

const MANCHESTER: u32 = 0x40;
const BIPHASE: u32 = 0x80;

/// What a blank keeps to be a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Image {
    config: u32,
    data: [u32; DATA],
    count: u8,
}

impl Card {
    /// None for a card that no reader would hear, and for one whose protocol the chip does not send.
    pub fn em4305(&self) -> Option<Image> {
        let line = self.protocol().shape().line;
        let modulation = match line {
            // The chip has no way to mark where the code starts, which the readers of these two may look for.
            _ if matches!(self.protocol(), Protocol::Noralsy | Protocol::InstaFob) => return None,
            Line::Manchester { .. } => MANCHESTER,
            Line::Biphase { .. } => BIPHASE,
            _ => return None,
        };
        self.as_heard()?;
        let count = self.round() / 32;
        let config = modulation | (line.cycles() / 2 - 1) | u32::from(CONFIG + count) << 14;
        let code = self.code();
        let mut data = [0; DATA];
        for (index, word) in data[..count.into()].iter_mut().enumerate() {
            // The lowest bit is the first one sent, and the chip splits the zeros.
            let bits = code.word(index).reverse_bits();
            *word = if matches!(line, Line::Biphase { split: true, .. }) { !bits } else { bits };
        }
        Some(Image { config, data, count })
    }
}

impl Image {
    /// Each word and its place, in the order in which they are written. The one that says how to send is the last, as for
    /// the [T5577](crate::t5577::Image::write).
    pub fn words(&self) -> impl Iterator<Item = (u8, u32)> {
        let data = self.data.into_iter().take(self.count.into());
        (CONFIG + 1..).zip(data).chain([(CONFIG, self.config)])
    }

    /// Writes all of it to a card that asks for no password.
    pub fn write(&self) -> Write {
        Write { image: *self, word: 0, bits: 0, left: 0, on: 0, gap: None, is_over: false }
    }
}

/// A write, as the times for which the field is on (high) and off (low). The field is on after it too.
#[derive(Clone, Debug)]
pub struct Write {
    image: Image,
    word: u8,
    bits: u64,
    /// How many of the bits are still to be sent, the highest one first.
    left: u8,
    /// For how long the field is on after the gap before any more bits, in microseconds.
    on: u32,
    /// The gap that comes next, in microseconds.
    gap: Option<u32>,
    is_over: bool,
}

// All in microseconds.
const WAKE: u32 = 8000;
/// The chip first looks whether the field is strong enough, and then keeps the word.
const KEEP: u32 = 1480 + 9340;
const STOP: u32 = 55 * CYCLE;
const ZERO: u32 = 23 * CYCLE;
const AFTER_GAP: u32 = 18 * CYCLE;
const ONE: u32 = 32 * CYCLE;

const COMMAND: u8 = 57;

/// The command to write one word.
fn command(at: u8, data: u32) -> u64 {
    // A zero to start with, and then the number of the command from its lowest bit, with a parity.
    const WRITE: u64 = 0b0_0101;

    let place = u64::from(at.reverse_bits() >> 4) << 3 | even_parity(at.into());
    // Each byte from its lowest bit with a parity, then a parity for each column, and a zero.
    let bytes = data.to_le_bytes();
    let columns = bytes.into_iter().fold(0, |columns, byte| columns ^ byte);
    let rows = bytes.into_iter().fold(WRITE << 7 | place, |bits, byte| {
        bits << 9 | u64::from(byte.reverse_bits()) << 1 | even_parity(byte.into())
    });
    rows << 9 | u64::from(columns.reverse_bits()) << 1
}

impl Iterator for Write {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        if let Some(gap) = self.gap.take() {
            self.on = AFTER_GAP;
            return Some(Pulse::low(gap));
        }
        if self.is_over {
            return None;
        }
        while self.left > 0 {
            self.left -= 1;
            if self.bits >> self.left & 1 == 0 {
                self.gap = Some(ZERO);
                return Some(Pulse::high(self.on));
            }
            self.on += ONE;
        }
        if self.word > 0 {
            self.on += KEEP;
        }
        match self.image.words().nth(self.word.into()) {
            Some((at, data)) => {
                self.word += 1;
                (self.bits, self.left, self.gap) = (command(at, data), COMMAND, Some(STOP));
                self.on += WAKE;
            }
            None => self.is_over = true,
        }
        Some(Pulse::high(self.on))
    }
}
