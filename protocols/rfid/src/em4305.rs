// SPDX-License-Identifier: GPL-3.0-only

//! Writing to an EM4305 or an EM4205, the blank that is in many cheap tags.
//!
//! Here a short gap in the field is a zero, and time without one is a one. The lengths and the numbers of the first word
//! are those of upstream (`lib/lfrfid/tools/em4305.c`), which has the latter from Proxmark3.

use oxiflipper_signal::Pulse;

use crate::code::{Line, even_parity};
use crate::decoder::Bits;
use crate::register::Register;
use crate::t5577::PskCarrier;
use crate::{CYCLE, Card, Protocol};

pub const WORDS: u8 = 16;
const PASSWORD: u8 = 2;
/// The word that says how the card sends. Those that it sends come right after it.
const CONFIG: u8 = 4;
/// How many words come after it that a chip sends. The last two of the sixteen say which ones are locked.
const DATA: usize = 9;

const LOCKS_WRITING: u32 = 1 << 20;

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

    /// Writes all of it. A chip that has a password takes nothing before it was given that, and then everything for as
    /// long as the field stays on. One that has none passes over it.
    pub fn write(&self, password: Option<u32>) -> Write {
        Write::new(Does::Write { image: *self, password })
    }
}

/// Asks a chip for the word that says how it sends and whether it takes a word from everybody. It changes nothing.
///
/// The answer comes once, right after the question. So the field has to be on for as long as a reader needs to hear
/// anything before this goes out.
pub fn ask() -> Write {
    Write::new(Does::Ask(CONFIG))
}

/// The same for any of its sixteen words, which [`EmWords`](crate::EmWords) hears. None for one that it does not have, and
/// for its password, which it never says.
pub fn ask_for(at: u8) -> Option<Write> {
    (at < WORDS && at != PASSWORD).then(|| Write::new(Does::Ask(at)))
}

/// Hears what a chip answers to [`ask`].
#[derive(Clone, Debug)]
pub struct Answer {
    bits: Bits,
    /// How it sends, as that word has it.
    config: u32,
}

impl Answer {
    /// What a chip with this card would answer. None for a card that the chip does not send.
    pub fn new(card: &Card) -> Option<Self> {
        card.em4305().map(|image| Self { bits: Bits::new(card.protocol().shape().line), config: image.config })
    }

    /// Whether the chip wants its password before it takes a word. None until it has answered.
    pub fn feed(&mut self, pulse: Pulse) -> Option<bool> {
        /// The way and the rate, which are those that the answer comes in.
        const SENDS: u32 = 0x3FF;

        let config = self.config;
        let is_it = |word: &u32| (word ^ config) & SENDS == 0;
        self.bits.feed(pulse, |register| answered(register).filter(is_it)).map(|word| word & LOCKS_WRITING != 0)
    }
}

/// How many bits a word takes with its parities.
const WORD: usize = 45;
/// How many of the yes before it are looked at. That is eight bits, 00001010, and where the bits begin is not known
/// before the first one that is not like the one before it.
const YES: usize = 3;

/// The word that a chip has just said.
pub(crate) fn answered(register: &Register<[u32]>) -> Option<u32> {
    word(register.last(YES + WORD)?)
}

/// The word of an answer, when it is one and all of its parities are right.
fn word(answer: u64) -> Option<u32> {
    if answer >> WORD != 0b010 || answer & 1 != 0 {
        return None;
    }
    let rows: [u32; 4] = core::array::from_fn(|row| (answer >> (36 - 9 * row)) as u32 & 0x1FF);
    let columns = rows.iter().fold(answer as u32 >> 1 & 0xFF, |columns, row| columns ^ row >> 1);
    let is_right = columns == 0 && rows.iter().all(|row| even_parity(u64::from(*row)) == 0);
    is_right.then(|| u32::from_le_bytes(rows.map(|row| ((row >> 1) as u8).reverse_bits())))
}

/// A write or a question, as the times for which the field is on (high) and off (low). The field is on after it too.
#[derive(Clone, Debug)]
pub struct Write {
    does: Does,
    command: u8,
    bits: u64,
    /// How many of the bits are still to be sent, the highest one first.
    left: u8,
    /// For how long the field is on after the gap before any more bits, in microseconds.
    on: u32,
    /// The gap that comes next, in microseconds.
    gap: Option<u32>,
    is_over: bool,
}

#[derive(Clone, Debug)]
enum Does {
    Write { image: Image, password: Option<u32> },
    Ask(u8),
}

impl Does {
    /// The bits of a command, and how many they are.
    fn command(&self, at: u8) -> Option<(u64, u8)> {
        match (self, at) {
            (Self::Ask(word), 0) => Some((READ << 7 | place(*word), 12)),
            (Self::Ask(_), _) => None,
            (Self::Write { password: Some(password), .. }, 0) => Some((LOGIN << WORD | data(*password), 50)),
            (Self::Write { image, password }, at) => {
                let (at, word) = image.words().nth((at - u8::from(password.is_some())).into())?;
                Some(((WRITE << 7 | place(at)) << WORD | data(word), 57))
            }
        }
    }
}

// All in microseconds.
const WAKE: u32 = 8000;
/// The chip first looks whether the field is strong enough, and then keeps the word.
const KEEP: u32 = 1480 + 9340;
const STOP: u32 = 55 * CYCLE;
const ZERO: u32 = 23 * CYCLE;
const AFTER_GAP: u32 = 18 * CYCLE;
const ONE: u32 = 32 * CYCLE;

// A zero to start with, and then the number of the command from its lowest bit, with a parity.
const LOGIN: u64 = 0b0_0011;
const WRITE: u64 = 0b0_0101;
const READ: u64 = 0b0_1001;

/// Which word it is about.
fn place(at: u8) -> u64 {
    u64::from(at.reverse_bits() >> 4) << 3 | even_parity(at.into())
}

/// Each byte from its lowest bit with a parity, then a parity for each column, and a zero.
fn data(word: u32) -> u64 {
    let bytes = word.to_le_bytes();
    let columns = bytes.into_iter().fold(0, |columns, byte| columns ^ byte);
    let rows = bytes
        .into_iter()
        .fold(0, |bits, byte| bits << 9 | u64::from(byte.reverse_bits()) << 1 | even_parity(byte.into()));
    rows << 9 | u64::from(columns.reverse_bits()) << 1
}

impl Write {
    const fn new(does: Does) -> Self {
        Self { does, command: 0, bits: 0, left: 0, on: 0, gap: None, is_over: false }
    }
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
        // The answer to a question comes at once.
        if self.command > 0 && matches!(self.does, Does::Write { .. }) {
            self.on += KEEP;
        }
        match self.does.command(self.command) {
            Some((bits, count)) => {
                self.command += 1;
                (self.bits, self.left, self.gap) = (bits, count, Some(STOP));
                self.on += WAKE;
            }
            None => self.is_over = true,
        }
        Some(Pulse::high(self.on))
    }
}
