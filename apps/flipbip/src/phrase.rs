// SPDX-License-Identifier: GPL-3.0-only

//! The words of a recovery phrase, from BIP39.

use oxiflipper_hash::sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::secret::Secret;

/// All of them, in the order of the alphabet, one to a line. No two begin with the same four letters.
const ENGLISH: &str = include_str!("english.txt");
const COUNT: usize = 2048;
/// Every so many words there is a sign that says where it begins, because the words are not equally long.
const APART: usize = 16;
const SIGNS: [u16; COUNT / APART] = signs();

/// The most words that a phrase has.
pub const MOST: usize = 24;
/// How long the longest phrase is, with its spaces.
pub const LONGEST: usize = MOST * 9 - 1;

const fn signs() -> [u16; COUNT / APART] {
    let (mut signs, mut word, mut at) = ([0; COUNT / APART], 1, 0);
    while word < COUNT {
        if ENGLISH.as_bytes()[at] == b'\n' {
            if word.is_multiple_of(APART) {
                signs[word / APART] = (at + 1) as u16;
            }
            word += 1;
        }
        at += 1;
    }
    signs
}

/// The words from this number on. There are 2048.
pub fn words_from(number: u16) -> impl Iterator<Item = &'static str> {
    let number = usize::from(number);
    let from = SIGNS.get(number / APART).map_or(ENGLISH.len(), |sign| usize::from(*sign));
    ENGLISH[from..].lines().skip(number % APART)
}

pub fn word(number: u16) -> &'static str {
    words_from(number).next().unwrap_or_default()
}

fn number_of(text: &str) -> Option<u16> {
    let (mut from, mut to) = (0, COUNT as u16);
    while from < to {
        let middle = u16::midpoint(from, to);
        match word(middle).cmp(text) {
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
            text.push(word(*number));
        }
        text
    }
}
