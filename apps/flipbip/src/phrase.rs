// SPDX-License-Identifier: GPL-3.0-only

//! The words of a recovery phrase, from BIP39.

use oxiflipper_hash::sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::secret::Secret;

/// All of them, in the order of the alphabet, one to a line. No two begin with the same four letters.
const ENGLISH: &[u8] = include_bytes!("english.txt");
const COUNT: usize = 2048;
/// Every so many words there is a sign that says where it begins, because the words are not equally long.
const APART: usize = 16;

/// The most words that a phrase has.
pub const MOST: usize = 24;
/// How long the longest phrase is, with its spaces.
pub const LONGEST: usize = MOST * (LETTERS + 1) - 1;
/// How long the longest word is.
const LETTERS: usize = 8;

/// The words as the program has them, in 5 KB and not in 13. Each has how many letters it begins with like the one before
/// it, in 2 bits, how many others it has but one, in 3 bits, and these letters, in 5 bits each. A word with a sign has all
/// of its letters.
struct Packed<const BYTES: usize> {
    bytes: [u8; BYTES],
    /// In bits, and so is `length`.
    signs: [u16; COUNT / APART],
    length: usize,
}

/// More than any number of bits that is read at once goes over, so there are always four bytes to read.
const AFTER: usize = 3;
static PACKED: Packed<{ pack::<{ ENGLISH.len() }>().length.div_ceil(8) + AFTER }> = pack();

const fn pack<const BYTES: usize>() -> Packed<BYTES> {
    let mut packed = Packed { bytes: [0; BYTES], signs: [0; COUNT / APART], length: 0 };
    let (mut word, mut before, mut start) = (0, 0, 0);
    while word < COUNT {
        let mut alike = 0;
        if word.is_multiple_of(APART) {
            packed.signs[word / APART] = packed.length as u16;
        } else {
            while alike < 3 && ENGLISH[before + alike] == ENGLISH[start + alike] {
                alike += 1;
            }
        }
        let mut end = start;
        while ENGLISH[end] != b'\n' {
            end += 1;
        }
        packed.put(alike, 2);
        packed.put(end - start - alike - 1, 3);
        let mut at = start + alike;
        while at < end {
            packed.put((ENGLISH[at] - b'a') as usize, 5);
            at += 1;
        }
        (word, before, start) = (word + 1, start, end + 1);
    }
    packed
}

impl<const BYTES: usize> Packed<BYTES> {
    const fn put(&mut self, number: usize, bits: usize) {
        let mut bit = 0;
        while bit < bits {
            self.bytes[self.length / 8] |= ((number >> bit & 1) as u8) << (self.length % 8);
            (self.length, bit) = (self.length + 1, bit + 1);
        }
    }

    fn take(&self, at: &mut usize, bits: usize) -> usize {
        let bytes = self.bytes.get(*at / 8..).and_then(<[u8]>::first_chunk).map_or(0, |four| u32::from_le_bytes(*four));
        let number = bytes as usize >> (*at % 8) & ((1 << bits) - 1);
        *at += bits;
        number
    }
}

/// One of the list. It may be one of somebody's phrase, so it leaves nothing behind.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Word {
    letters: Zeroizing<[u8; LETTERS]>,
    count: usize,
}

impl Word {
    pub fn as_str(&self) -> &str {
        str::from_utf8(self.letters.get(..self.count).unwrap_or_default()).unwrap_or_default()
    }

    /// What it begins with.
    pub fn start(mut self, count: usize) -> Self {
        self.count = self.count.min(count);
        self
    }
}

/// The words from this number on. There are 2048.
pub fn words_from(number: u16) -> impl Iterator<Item = Word> {
    let number = usize::from(number);
    let (mut at, first) = PACKED.signs.get(number / APART).map_or((0, COUNT), |sign| (usize::from(*sign), number));
    let mut left = COUNT - first / APART * APART;
    let mut word = Word::default();
    let words = core::iter::from_fn(move || {
        left = left.checked_sub(1)?;
        let alike = PACKED.take(&mut at, 2);
        word.count = alike + 1 + PACKED.take(&mut at, 3);
        for place in word.letters.iter_mut().take(word.count).skip(alike) {
            *place = b'a' + PACKED.take(&mut at, 5) as u8;
        }
        Some(word.clone())
    });
    words.skip(number % APART)
}

pub fn word(number: u16) -> Word {
    words_from(number).next().unwrap_or_default()
}

fn number_of(text: &str) -> Option<u16> {
    let (mut from, mut to) = (0, COUNT as u16);
    while from < to {
        let middle = u16::midpoint(from, to);
        match word(middle).as_str().cmp(text) {
            core::cmp::Ordering::Equal => return Some(middle),
            core::cmp::Ordering::Less => from = middle + 1,
            core::cmp::Ordering::Greater => to = middle,
        }
    }
    None
}

/// How many words a phrase can have here. BIP39 also has 15 and 21, which Momentum's app takes for a mistake, so a
/// wallet that had them would only open in one of the two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Twelve,
    Eighteen,
    TwentyFour,
}

impl Size {
    /// In the order of Momentum's app, whose first one is the longest.
    pub const ALL: [Self; 3] = [Self::TwentyFour, Self::Twelve, Self::Eighteen];

    pub const fn words(self) -> usize {
        match self {
            Self::Twelve => 12,
            Self::Eighteen => 18,
            Self::TwentyFour => 24,
        }
    }

    fn of(words: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.words() == words)
    }

    /// How many bytes of chance are behind it.
    pub const fn entropy(self) -> usize {
        self.words() * 4 / 3
    }
}

/// Words that belong together: the last one has a few bits of a hash of the others.
#[derive(Clone, PartialEq, Eq)]
pub struct Phrase {
    words: [u16; MOST],
    size: Size,
}

impl Drop for Phrase {
    fn drop(&mut self) {
        self.words.zeroize();
    }
}

/// Eleven bits for each word.
fn bits(words: &[u16]) -> Zeroizing<[u8; 33]> {
    let mut bits = Zeroizing::new([0; 33]);
    let ones = words.iter().zip(0..).flat_map(|(word, at)| (0..11).map(move |bit| (at * 11 + bit, word >> (10 - bit))));
    ones.for_each(|(place, bit): (usize, u16)| bits[place / 8] |= ((bit & 1) as u8) << (7 - place % 8));
    bits
}

impl Phrase {
    /// None when it is not one of the sizes, or when the words do not belong together.
    pub fn new(words: &[u16]) -> Option<Self> {
        let size = Size::of(words.len())?;
        let phrase = Self::of_entropy(&bits(words)[..size.entropy()])?;
        (phrase.words() == words).then_some(phrase)
    }

    /// The phrase that says these 16, 24 or 32 bytes.
    pub fn of_entropy(entropy: &[u8]) -> Option<Self> {
        let size = Size::ALL.into_iter().find(|size| size.entropy() == entropy.len())?;
        let mut bytes = Zeroizing::new([0; 33]);
        bytes[..entropy.len()].copy_from_slice(entropy);
        bytes[entropy.len()] = Zeroizing::new(sha256(&[entropy]))[0];
        let mut words = [0; MOST];
        for (at, word) in words.iter_mut().enumerate().take(size.words()) {
            *word =
                (at * 11..at * 11 + 11).fold(0, |word, bit| word << 1 | u16::from(bytes[bit / 8] >> (7 - bit % 8) & 1));
        }
        Some(Self { words, size })
    }

    /// The words of a text, in small letters and with one space between two of them.
    pub fn read(text: &str) -> Option<Self> {
        let mut words = Zeroizing::new([0; MOST]);
        let mut count = 0;
        for text in text.split(' ') {
            *words.get_mut(count)? = number_of(text)?;
            count += 1;
        }
        Self::new(&words[..count])
    }

    pub fn words(&self) -> &[u16] {
        &self.words[..self.size.words()]
    }

    pub fn text(&self) -> Secret<LONGEST> {
        let mut text = Secret::new();
        for (at, number) in self.words().iter().enumerate() {
            text.push(if at == 0 { "" } else { " " });
            text.push(word(*number).as_str());
        }
        text
    }
}
