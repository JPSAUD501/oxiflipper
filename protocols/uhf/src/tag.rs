// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// The parts of the memory of a tag. The values are the ones of the standard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bank {
    /// The two passwords: four bytes to kill the tag, and four to change it.
    Reserved = 0,
    /// A sum, the [`Control`] and the code of the tag.
    Epc = 1,
    /// Who made the chip, and often its own number.
    Tid = 2,
    User = 3,
}

/// Up to so many words of two bytes, which is what the memory of a tag is counted in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Words<const MOST: usize> {
    /// Those past the count are zero.
    words: [[u8; 2]; MOST],
    count: usize,
}

impl<const MOST: usize> Default for Words<MOST> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MOST: usize> Words<MOST> {
    /// None at all.
    pub const fn new() -> Self {
        Self { words: [[0; 2]; MOST], count: 0 }
    }

    /// Is None for half a word, and for too many.
    pub fn of(bytes: &[u8]) -> Option<Self> {
        let (words, rest) = bytes.as_chunks();
        let mut all = Self::new();
        all.words.get_mut(..words.len())?.copy_from_slice(words);
        all.count = words.len();
        rest.is_empty().then_some(all)
    }

    /// Reads hexadecimal digits, four for each word, as they are written.
    pub fn of_digits(text: &str) -> Option<Self> {
        let (digits, rest) = text.as_bytes().as_chunks::<4>();
        let digit = |digit: u8| char::from(digit).to_digit(16);
        let mut all = Self::new();
        for (word, [a, b, c, d]) in all.words.get_mut(..digits.len())?.iter_mut().zip(digits) {
            let value = digit(*a)? << 12 | digit(*b)? << 8 | digit(*c)? << 4 | digit(*d)?;
            *word = (value as u16).to_be_bytes();
        }
        all.count = digits.len();
        rest.is_empty().then_some(all)
    }

    pub fn bytes(&self) -> &[u8] {
        self.words[..self.count].as_flattened()
    }

    /// How many words.
    pub const fn count(&self) -> usize {
        self.count
    }
}

/// The digits, without anything between them.
impl<const MOST: usize> fmt::Display for Words<MOST> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.bytes().iter().try_for_each(|byte| write!(f, "{byte:02X}"))
    }
}

/// The word before the code, which the standard calls the protocol control. Its first five bits say how many words the code
/// has, and the others what kind of code it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Control(pub u16);

impl Control {
    /// How many words of code follow.
    pub const fn words(self) -> usize {
        (self.0 >> 11) as usize
    }

    const fn with_words(self, count: usize) -> Self {
        Self(self.0 & 0x07FF | (count as u16) << 11)
    }
}

/// What a tag answers with: its code, and what it says about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Epc {
    control: Control,
    code: Words<31>,
}

impl Epc {
    /// The control always says how long the code is, whatever it said before.
    pub const fn new(control: Control, code: Words<31>) -> Self {
        Self { control: control.with_words(code.count), code }
    }

    pub const fn control(&self) -> Control {
        self.control
    }

    pub const fn code(&self) -> &Words<31> {
        &self.code
    }

    /// The sum that the tag sends after them.
    pub fn crc(&self) -> u16 {
        crc(self.control.0.to_be_bytes().iter().chain(self.code.bytes()))
    }
}

/// CRC-16/GENIBUS, which the standard has for what a tag sends.
pub fn crc<'a>(bytes: impl IntoIterator<Item = &'a u8>) -> u16 {
    let sum = bytes.into_iter().fold(0xFFFF_u16, |sum, byte| {
        (0..8).fold(sum ^ u16::from(*byte) << 8, |sum, _| if sum >> 15 == 1 { sum << 1 ^ 0x1021 } else { sum << 1 })
    });
    !sum
}

/// Without a password, each is 0. A tag with no password to kill it cannot be killed, and one with none for changes takes
/// them from anybody.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Passwords {
    pub kill: u32,
    pub access: u32,
}

impl fmt::Display for Passwords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08X}{:08X}", self.kill, self.access)
    }
}

/// What is known of a tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tag {
    pub epc: Epc,
    /// How strong its answer was, in dBm.
    pub strength: i8,
    /// Empty when it has none, or when it was not read.
    pub tid: Words<64>,
    pub user: Words<64>,
    /// None when they are locked, or were not read.
    pub passwords: Option<Passwords>,
}

/// What of a tag can be locked, each by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    KillPassword,
    AccessPassword,
    Epc,
    Tid,
    /// The memory of the person, or the first file of it in newer tags.
    User,
}

/// What a lock does. A locked bank can be written only with the password for changes, and a locked password not even read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lock {
    Off,
    /// It can never be locked again.
    OffForever,
    On,
    /// It can never be written again, by anyone.
    OnForever,
}

impl Lock {
    /// The 20 bits that the standard has for it: which of the two bits of each target change, and what they become.
    pub const fn bits(self, target: Target) -> u32 {
        let (mask, action) = match self {
            Self::Off => (0b11, 0b00),
            // Both bits. With the second alone, what is locked now would be locked for good.
            Self::OffForever => (0b11, 0b01),
            Self::On => (0b10, 0b10),
            Self::OnForever => (0b11, 0b11),
        };
        (mask << 10 | action) << (8 - 2 * target as u32)
    }
}

/// Where a reader is used, which says on what frequencies it may send. The first channel and the step are the ones of the
/// document of the M100. It does not say where they end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    /// From 920.125 MHz, in steps of 0.25.
    China900,
    /// From 902.25 MHz, in steps of 0.5.
    Usa,
    /// From 865.1 MHz, in steps of 0.2.
    Europe,
    /// From 840.125 MHz, in steps of 0.25.
    China800,
    /// From 917.1 MHz, in steps of 0.2.
    Korea,
}

impl Region {
    pub const ALL: [Self; 5] = [Self::Usa, Self::Europe, Self::Korea, Self::China800, Self::China900];
}
