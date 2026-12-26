// SPDX-License-Identifier: GPL-3.0-only

//! Writing to an EM4305 or an EM4205, the blank that is in many cheap tags.
//!
//! Here a short gap in the field is a zero, and time without one is a one. The lengths and the numbers of the first word
//! are those of upstream (`lib/lfrfid/tools/em4305.c`), which has the latter from Proxmark3.

use oxiflipper_signal::Pulse;

use crate::code::{Line, even_parity};
use crate::t5577::PskCarrier;
use crate::{CYCLE, Card, Protocol};

/// The word that says how the card sends. Those that it sends come right after it.
const CONFIG: u8 = 4;
/// How many words come after it that a chip sends. The last two of the sixteen say which ones are locked.
const DATA: usize = 9;

/// How a chip sends and what it asks for, which is what word 4 says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    pub modulation: Modulation,
    pub rate: Rate,
    pub carrier: PskCarrier,
    /// Wants the password before it shows a word when it is asked for one. What it sends by itself, everybody hears.
    pub locks_reading: bool,
    /// The same for the words that are not data.
    pub locks_reading_system: bool,
    /// Wants the password before it takes a word.
    pub locks_writing: bool,
    /// The same for the words that are not data.
    pub locks_writing_system: bool,
    /// Sends a word after it was written.
    pub shows_what_was_written: bool,
    /// Obeys the command to go silent.
    pub can_be_disabled: bool,
    /// Sends nothing by itself.
    pub waits_for_reader: bool,
    pub is_inverted: bool,
    /// Says who made it before what it sends, which readers for pigeons want.
    pub is_for_pigeons: bool,
}

/// The chip in cheap tags has the first three. The others are in relatives of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Modulation {
    Direct,
    Manchester,
    /// A one stays at its level, and a zero is split.
    Biphase,
    Miller,
    Psk1,
    Psk2,
    Psk3,
    Fsk1 = 8,
    Fsk2,
}

/// How many cycles a bit takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Rate {
    Rf8 = 8,
    Rf16 = 16,
    Rf32 = 32,
    /// Only the chips with a large capacitor inside (330 pF) have it.
    Rf40 = 40,
    Rf64 = 64,
}

impl Config {
    pub const fn new(modulation: Modulation, rate: Rate) -> Self {
        Self {
            modulation,
            rate,
            carrier: PskCarrier::Rf2,
            locks_reading: false,
            locks_reading_system: false,
            locks_writing: false,
            locks_writing_system: false,
            shows_what_was_written: false,
            can_be_disabled: false,
            waits_for_reader: false,
            is_inverted: false,
            is_for_pigeons: false,
        }
    }

    fn word(self, last: u8) -> u32 {
        let flags = [
            self.locks_reading,
            self.locks_reading_system,
            self.locks_writing,
            self.locks_writing_system,
            self.shows_what_was_written,
            self.can_be_disabled,
            self.waits_for_reader,
            self.is_inverted,
            self.is_for_pigeons,
        ];
        let flags = flags.into_iter().rev().fold(0, |flags, flag| flags << 1 | u32::from(flag));
        flags << 18
            | u32::from(last) << 14
            | (self.carrier as u32) << 10
            | (self.modulation as u32) << 6
            | (self.rate as u32 / 2 - 1)
    }
}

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
            Line::Manchester { .. } => Modulation::Manchester,
            Line::Biphase { .. } => Modulation::Biphase,
            _ => return None,
        };
        self.as_written()?;
        let rate = match line.cycles() {
            16 => Rate::Rf16,
            32 => Rate::Rf32,
            40 => Rate::Rf40,
            _ => Rate::Rf64,
        };
        let code = self.corrected().code();
        let data: [u32; 4] = core::array::from_fn(|index| {
            // The lowest bit is the first one sent, and the chip splits the zeros.
            let bits = code.word(index).reverse_bits();
            if matches!(line, Line::Biphase { split: true, .. }) { !bits } else { bits }
        });
        Image::new(Config::new(modulation, rate), &data[..usize::from(self.round() / 32)])
    }
}

impl Image {
    /// A chip that sends these words, whoever understands them. None for more than nine of them, and for none.
    pub fn new(config: Config, data: &[u32]) -> Option<Self> {
        let mut image = Self { config: 0, data: [0; DATA], count: data.len() as u8 };
        image.data.get_mut(..data.len())?.copy_from_slice(data);
        image.config = config.word(CONFIG + image.count);
        (image.count > 0).then_some(image)
    }

    /// The words of an image as [`words`](Self::words) gives them, that which says how to send first. None when that one
    /// does not say how many the others are.
    pub fn of_words(config: u32, data: &[u32]) -> Option<Self> {
        let mut image = Self { config, data: [0; DATA], count: data.len() as u8 };
        image.data.get_mut(..data.len())?.copy_from_slice(data);
        let is_whole = config >> 14 & 0xF == u32::from(CONFIG + image.count) && image.count > 0;
        is_whole.then_some(image)
    }

    /// Each word and its place, in the order in which they are written. The one that says how to send is the last.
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
