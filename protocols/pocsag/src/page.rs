// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Fault;
use oxiflipper_stays::Stays;

use crate::word::Content;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Speed {
    Baud512,
    Baud1200,
    Baud2400,
}

/// What the network says that a page is. The standard has four without a meaning, and people call them A to D.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Function {
    /// By custom, digits.
    A,
    /// By custom, a call without a text. If there is something in it, no alphabet is the usual one.
    B,
    /// By custom, a call with a text.
    C,
    /// By custom, a text.
    D,
}

/// Nothing in a page says which one it is written in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alphabet {
    /// `0123456789*U -)(`, four bits each.
    Digits,
    /// ASCII, seven bits each. Some countries have letters of their own where ASCII has brackets.
    Letters,
}

/// Who is called, and how.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Call {
    pub speed: Speed,
    /// The number of the pager, also called its RIC or cap code. It has 21 bits.
    pub address: u32,
    pub function: Function,
    /// The end of the page is missing: the signal was over before it, or there was no more room in [`Heard`].
    pub is_cut: bool,
}

/// A page, wherever it is kept.
#[derive(Clone, Copy, Debug)]
pub struct Page<'a> {
    pub call: Call,
    pub(crate) contents: &'a [Content],
}

/// A page by itself, as it was heard or read from a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Heard {
    call: Call,
    contents: [Content; Heard::MOST],
    count: u8,
}

/// The letters of a page.
#[derive(Clone, Debug)]
pub struct Text<'a> {
    contents: &'a [Content],
    alphabet: Alphabet,
    /// The bit that comes next.
    at: usize,
}

const DIGITS: &[u8; 16] = b"0123456789*U -)(";

impl Speed {
    pub const ALL: [Self; 3] = [Self::Baud512, Self::Baud1200, Self::Baud2400];

    pub const fn bits_per_second(self) -> u32 {
        match self {
            Self::Baud512 => 512,
            Self::Baud1200 => 1200,
            Self::Baud2400 => 2400,
        }
    }
}

impl Function {
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];

    /// The one that pages of this kind are read with, unless the person says otherwise.
    pub const fn alphabet(self) -> Option<Alphabet> {
        match self {
            Self::A => Some(Alphabet::Digits),
            Self::B => None,
            Self::C | Self::D => Some(Alphabet::Letters),
        }
    }
}

impl Alphabet {
    const fn bits(self) -> usize {
        match self {
            Self::Digits => 4,
            Self::Letters => 7,
        }
    }

    /// What the rest of the last word is filled with: spaces, or nothing.
    const fn filler(self) -> u8 {
        match self {
            Self::Digits => 12,
            Self::Letters => 0,
        }
    }

    fn number(self, letter: u8) -> Option<u8> {
        match self {
            Self::Digits => DIGITS.iter().position(|digit| *digit == letter).map(|at| at as u8),
            Self::Letters => (1..0x80).contains(&letter).then_some(letter),
        }
    }
}

impl<'a> Page<'a> {
    /// Its letters in this alphabet. The one that [`Function::alphabet`] names is what the app shows.
    ///
    /// What the sender put there comes out as it is, such as the ends of lines and other characters that nobody sees.
    /// A page of digits has spaces at its end, up to a multiple of five.
    pub const fn text(&self, alphabet: Alphabet) -> Text<'a> {
        Text { contents: self.contents, alphabet, at: 0 }
    }

    /// The text as the app has it, which is empty for a page without a usual alphabet.
    pub(crate) const fn usual_text(&self) -> Text<'a> {
        match self.call.function.alphabet() {
            Some(alphabet) => self.text(alphabet),
            None => Text { contents: &[], alphabet: Alphabet::Letters, at: 0 },
        }
    }

    /// How many of its words had more mistakes than can be corrected. They are in the text as they were heard.
    pub fn damaged(&self) -> usize {
        self.contents.iter().filter(|content| content.is_damaged()).count()
    }

    /// Whether nothing came with the call.
    pub const fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    /// Whether the network said the same again.
    pub fn is_same(&self, other: &Page<'_>) -> bool {
        let bits = |content: &Content| content.bits();
        self.call.address == other.call.address
            && self.call.function == other.call.function
            && self.contents.iter().map(bits).eq(other.contents.iter().map(bits))
    }
}

impl Heard {
    /// The words of one page: 700 digits or 400 letters. The standard has no limit, and pagers show less.
    pub(crate) const MOST: usize = 140;
    /// How long a text can be, in the alphabet with the shortest letters.
    pub(crate) const LONGEST_TEXT: usize = Self::MOST * Content::BITS / 4;

    pub(crate) const fn start(call: Call) -> Self {
        Self { call, contents: [Content::new(0, false); Self::MOST], count: 0 }
    }

    /// A page with this text in the usual alphabet of its function. Without one, there can be no text.
    pub fn new(call: Call, text: &[u8]) -> Result<Self, Fault> {
        let mut page = Self::start(call);
        let Some(alphabet) = call.function.alphabet() else {
            return if text.is_empty() { Ok(page) } else { Err(Fault::OutOfRange) };
        };
        let bits = alphabet.bits();
        let bit = |at: usize| {
            let letter = text.get(at / bits).map_or(Some(alphabet.filler()), |letter| alphabet.number(*letter));
            Ok(u32::from(letter.ok_or(Fault::OutOfRange)? >> (at % bits) & 1))
        };
        let count = (text.len() * bits).div_ceil(Content::BITS);
        if count > Self::MOST {
            return Err(Fault::TooLong);
        }
        for first in (0..count).map(|word| word * Content::BITS) {
            let content = (first..first + Content::BITS).try_fold(0, |content, at| Ok(content << 1 | bit(at)?))?;
            page.add(Content::new(content, false));
        }
        Ok(page)
    }

    pub fn page(&self) -> Page<'_> {
        Page { call: self.call, contents: &self.contents[..self.count.into()] }
    }

    pub(crate) fn add(&mut self, content: Content) {
        match self.contents.get_mut(usize::from(self.count)) {
            Some(place) => {
                *place = content;
                self.count += 1;
            }
            None => self.cut(),
        }
    }

    pub(crate) const fn cut(&mut self) {
        self.call.is_cut = true;
    }
}

impl Text<'_> {
    /// From this letter on.
    pub(crate) const fn from(self, at: usize) -> Self {
        Self { at: at * self.alphabet.bits(), ..self }
    }
}

impl Iterator for Text<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        let bits = self.alphabet.bits();
        let mut number = 0;
        // The lowest bit of a letter is sent first.
        for (bit, at) in (self.at..self.at + bits).enumerate() {
            let content = self.contents.get(at / Content::BITS)?.bits();
            number |= (content >> (Content::BITS - 1 - at % Content::BITS) & 1) << bit;
        }
        let letter = match self.alphabet {
            Alphabet::Digits => DIGITS[number as usize],
            // The page is over, whatever else its last words are filled with.
            Alphabet::Letters if number == 0 => return None,
            Alphabet::Letters => number as u8,
        };
        self.at += bits;
        Some(char::from(letter))
    }
}
