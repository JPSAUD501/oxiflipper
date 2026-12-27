// SPDX-License-Identifier: GPL-3.0-only

use crate::Flaw;

/// The letters of a pack, in the format of u8g2.
///
/// All of the file is in memory, because each letter is looked up as it is written. It is checked once, and after that no
/// letter can be wrong.
#[derive(Clone, Copy, Debug)]
pub struct Font<'a> {
    bytes: &'a [u8],
}

/// The start of the same file, for whoever goes through the letters once, with only a piece of the file in memory. They come
/// after it, one after the other, and those above U+00FF after all others.
#[derive(Clone, Copy, Debug)]
pub struct FontStart([u8; HEADER]);

/// One letter. Its place is counted from where the letter before it ended, on the line that letters stand on.
#[derive(Clone, Copy, Debug)]
pub struct Glyph<'a> {
    pub width: u8,
    pub height: u8,
    /// How far to the right its first column is.
    pub left: i8,
    /// How far above the line its lowest row is.
    pub bottom: i8,
    /// How far to the right the next letter starts.
    pub advance: i8,
    /// How many bits the length of a run has, first of a clear and then of a dark one.
    lengths: [u8; 2],
    runs: Bits<'a>,
}

/// The lowest bit of each byte is the first.
#[derive(Clone, Copy, Debug)]
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// Letters one after the other: the code in one or two bytes, the length of all of it in one, and the dots.
#[derive(Clone, Copy, Debug)]
struct List<'a> {
    rest: &'a [u8],
    has_long_codes: bool,
}

const HEADER: usize = 23;
/// How many bits each number at the start of a letter has: width, height, left, bottom and advance. The two before them
/// are for the runs.
const RUN_BITS: usize = 2;
const NUMBER_BITS: usize = 4;
const LINE: usize = 10;
const ABOVE: usize = 15;
const BELOW: usize = 16;
const CAPITALS: usize = 17;
const SMALL: usize = 19;
const LONG_CODES: usize = 21;

impl<'a> Font<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, Flaw> {
        if bytes.len() <= HEADER {
            return Err(Flaw::CutShort);
        }
        check_numbers(bytes)?;
        let font = Self { bytes };
        let short = font.check(List { rest: &bytes[HEADER..], has_long_codes: false })?;
        // Where the capital and the small letters start has to be a letter, or else others would come out.
        if !short.capitals || !short.small {
            return Err(Flaw::OtherKind);
        }
        if let Some(list) = font.long_codes(0)? {
            font.check(list)?;
            font.long_codes(u16::MAX)?;
        }
        Ok(font)
    }

    /// The bytes of a font that [`new`](Self::new) took before, which are not checked a second time. With any others a letter
    /// can come out wrong, and nothing worse than that.
    pub fn again(bytes: &'a [u8]) -> Option<Self> {
        let is_one = bytes.len() > HEADER && bytes[RUN_BITS..LINE - 1].iter().all(|bits| *bits <= 8);
        is_one.then_some(Self { bytes })
    }

    /// How tall a line is, with the space between two of them.
    pub const fn line(&self) -> u8 {
        self.bytes[LINE]
    }

    /// How far a letter goes above and below the line that it stands on.
    pub fn above(&self) -> u8 {
        (self.bytes[ABOVE] as i8).max(0) as u8
    }

    pub fn below(&self) -> u8 {
        (self.bytes[BELOW] as i8).min(0).unsigned_abs()
    }

    /// None for a letter that it does not have.
    pub fn glyph(&self, letter: char) -> Option<Glyph<'a>> {
        let code = u16::try_from(u32::from(letter)).ok()?;
        let mut list = if code > 0xFF {
            self.long_codes(code).ok()??
        } else {
            let start = match code {
                0x61.. => self.word(SMALL),
                0x41.. => self.word(CAPITALS),
                _ => 0,
            };
            List { rest: self.bytes.get(HEADER + usize::from(start)..)?, has_long_codes: false }
        };
        loop {
            let (found, data) = list.next().ok()??;
            if found == code {
                return Glyph::read(self.bytes, data);
            }
        }
    }

    /// How many dots a text takes. A letter that is not there takes none.
    pub fn width(&self, text: &str) -> i32 {
        let mut glyphs = text.chars().filter_map(|letter| self.glyph(letter));
        let Some(mut last) = glyphs.next() else { return 0 };
        let mut width = 0;
        for glyph in glyphs {
            width += i32::from(last.advance);
            last = glyph;
        }
        // The space after the last one is not part of the text, but a blank is nothing else.
        width + if last.width == 0 { last.advance.into() } else { i32::from(last.left) + i32::from(last.width) }
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_be_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    /// The part of the letters above U+00FF where this one would be. None when there are none.
    ///
    /// They start with a table: how far to go on from the last place, and the last code that is there.
    fn long_codes(&self, code: u16) -> Result<Option<List<'a>>, Flaw> {
        let start = usize::from(self.word(LONG_CODES));
        if start == 0 {
            return Ok(None);
        }
        let mut table = self.bytes.get(HEADER + start..).ok_or(Flaw::CutShort)?;
        let mut rest = table;
        loop {
            let ([far_high, far_low, last_high, last_low], after) = table.split_first_chunk().ok_or(Flaw::CutShort)?;
            rest = rest.get(u16::from_be_bytes([*far_high, *far_low]).into()..).ok_or(Flaw::CutShort)?;
            if u16::from_be_bytes([*last_high, *last_low]) >= code {
                return Ok(Some(List { rest, has_long_codes: true }));
            }
            table = after;
        }
    }

    fn check(&self, mut list: List<'a>) -> Result<Starts, Flaw> {
        let mut starts = Starts::default();
        loop {
            let at = self.bytes.len() - list.rest.len() - HEADER;
            starts.capitals |= at == usize::from(self.word(CAPITALS));
            starts.small |= at == usize::from(self.word(SMALL));
            let Some((_, data)) = list.next()? else { return Ok(starts) };
            let glyph = Glyph::read(self.bytes, data).ok_or(Flaw::CutShort)?;
            glyph.try_runs(|_, _, _| {}).ok_or(Flaw::CutShort)?;
        }
    }
}

impl FontStart {
    pub const BYTES: usize = HEADER;
    /// What a letter can take in the file, at most.
    pub const LONGEST_LETTER: usize = u8::MAX as usize;

    /// Takes the first [`BYTES`](Self::BYTES) of the file.
    pub fn new(start: &[u8]) -> Result<Self, Flaw> {
        check_numbers(start.get(..HEADER).ok_or(Flaw::CutShort)?)?;
        start.first_chunk().map(|start| Self(*start)).ok_or(Flaw::CutShort)
    }

    /// The letter that these bytes start with, its code, and how many of them it takes. None at the end of the letters up
    /// to U+00FF. Nothing is wrong with one that this gives.
    pub fn letter<'a>(&self, bytes: &'a [u8]) -> Result<Option<(u8, Glyph<'a>, usize)>, Flaw> {
        let mut list = List { rest: bytes, has_long_codes: false };
        let Some((code, data)) = list.next()? else { return Ok(None) };
        let glyph = Glyph::read(&self.0, data).ok_or(Flaw::CutShort)?;
        glyph.try_runs(|_, _, _| {}).ok_or(Flaw::CutShort)?;
        Ok(Some((code as u8, glyph, bytes.len() - list.rest.len())))
    }
}

/// Whether each number of a letter fits in what we have for it.
fn check_numbers(start: &[u8]) -> Result<(), Flaw> {
    if start[RUN_BITS..LINE - 1].iter().any(|bits| *bits > 8) { Err(Flaw::OtherKind) } else { Ok(()) }
}

/// Whether the places that the header has are places where a letter starts.
#[derive(Default)]
struct Starts {
    capitals: bool,
    small: bool,
}

impl<'a> List<'a> {
    /// The next letter with its dots, or None at the end.
    fn next(&mut self) -> Result<Option<(u16, &'a [u8])>, Flaw> {
        let (code, length, head) = match (self.has_long_codes, self.rest) {
            (false, [_, 0, ..]) => return Ok(None),
            (false, [code, length, ..]) => (u16::from(*code), *length, 2),
            // The last zero of a file is not there when it was made from C, where every text has one at its end.
            (true, [0, 0, ..] | [0] | []) => return Ok(None),
            (true, [high, low, length, ..]) => (u16::from_be_bytes([*high, *low]), *length, 3),
            _ => return Err(Flaw::CutShort),
        };
        let length = usize::from(length);
        if length < head {
            return Err(Flaw::OtherKind);
        }
        let (letter, rest) = self.rest.split_at_checked(length).ok_or(Flaw::CutShort)?;
        self.rest = rest;
        Ok(Some((code, &letter[head..])))
    }
}

impl<'a> Glyph<'a> {
    fn read(font: &[u8], data: &'a [u8]) -> Option<Self> {
        let mut bits = Bits { bytes: data, at: 0 };
        let [width, height, left, bottom, advance] =
            [0, 1, 2, 3, 4].map(|at| bits.take(font[NUMBER_BITS + at]).map(|number| (number, font[NUMBER_BITS + at])));
        // Numbers that can be negative have the middle of what fits as their zero.
        let signed = |(number, bits): (u8, u8)| number.wrapping_sub((1_u16 << bits >> 1) as u8) as i8;
        Some(Self {
            width: width?.0,
            height: height?.0,
            left: signed(left?),
            bottom: signed(bottom?),
            advance: signed(advance?),
            lengths: [font[RUN_BITS], font[RUN_BITS + 1]],
            runs: bits,
        })
    }

    /// Its dark dots, as rows of them: the column and the row where one starts, from the left and the top, and how long it
    /// is.
    pub fn runs(&self, each: impl FnMut(u8, u8, u8)) {
        // A font only opens when none of its letters is cut short.
        let _ = self.try_runs(each);
    }

    fn try_runs(&self, mut each: impl FnMut(u8, u8, u8)) -> Option<()> {
        let mut bits = self.runs;
        let (width, area) = (u32::from(self.width), u32::from(self.width) * u32::from(self.height));
        let mut at = 0;
        while at < area {
            let [clear, dark] = self.lengths.map(|length| bits.take(length));
            let (clear, dark) = (u32::from(clear?), u32::from(dark?));
            // The same two lengths go on for as long as there is a 1 after them.
            loop {
                at += clear;
                let end = at + dark;
                while at < end.min(area) {
                    let row_end = (at / width + 1) * width;
                    let length = end.min(row_end) - at;
                    each((at % width) as u8, (at / width) as u8, length as u8);
                    at += length;
                }
                at = end;
                if bits.take(1)? == 0 {
                    break;
                }
            }
        }
        Some(())
    }
}

impl Bits<'_> {
    /// Up to 8 of them, as a number.
    fn take(&mut self, count: u8) -> Option<u8> {
        let end = self.at + usize::from(count);
        if end > self.bytes.len() * 8 {
            return None;
        }
        let byte = |at: usize| self.bytes.get(at).copied().unwrap_or(0);
        let two = u16::from_le_bytes([byte(self.at / 8), byte(self.at / 8 + 1)]);
        let number = two >> (self.at % 8) & ((1 << count) - 1);
        self.at = end;
        Some(number as u8)
    }
}
