// SPDX-License-Identifier: GPL-3.0-only

//! Intel HEX, the text in which a program for an AVR is saved. Its records are those of the "Hexadecimal Object File
//! Format Specification", revision A, of 1988.

use core::fmt;
use core::ops::Deref;

/// The last line of a file.
pub const END: &[u8] = b":00000001FF\r\n";

/// How many bytes a line has when they come in a row.
const PER_LINE: usize = 32;
/// The count, the address, the type and the sum.
const FRAME: usize = 5;

/// Reads a file as it comes, in pieces of any size.
///
/// A file can have a mistake anywhere, so read it once to the end before you erase a chip for it.
#[derive(Clone, Debug)]
pub struct Reader {
    bytes: [u8; FRAME + 0xFF],
    digits: usize,
    state: State,
    line: u32,
    /// What is added to the address of a record.
    base: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Before the colon.
    Start {
        is_blank: bool,
    },
    Record,
    /// After the last digit, or after what was wrong.
    Rest,
    /// The last record was there.
    Over,
}

/// Bytes that go to this address and those after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record<'a> {
    pub at: u32,
    pub bytes: &'a [u8],
}

/// What is wrong with a file, and where.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    /// The first line is 1.
    pub line: u32,
    pub fault: Fault,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The line does not start with a colon.
    NotRecord,
    NotHex,
    /// The line has not as many bytes as it says.
    Short,
    Sum,
    /// A type of record that does not exist.
    Kind(u8),
    /// The file stops without its last line, so a part of it is missing.
    NoEnd,
}

/// Turns bytes into lines, as Momentum's app does.
#[derive(Clone, Debug)]
pub struct Writer {
    at: u32,
    /// The upper half of the address that the file has said.
    upper: u16,
}

/// A line of a file, with its end.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Line {
    text: [u8; Self::LONGEST],
    length: usize,
}

/// Joins records into blocks for [`Write`](crate::Write), which writes a page in one go only when it has all of it.
///
/// What is between two records of a block becomes FF. That is what an erased flash has, but it is wrong for an EEPROM:
/// write its records as they come.
#[derive(Clone, Debug, Default)]
pub struct Blocks {
    now: Block,
}

/// A piece of the flash. It ends before the next multiple of 256.
#[derive(Clone, Debug)]
pub struct Block {
    start: u32,
    bytes: [u8; Self::SIZE],
    /// From here up to there, without that one. They are the same as long as it is empty.
    from: usize,
    to: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub const fn new() -> Self {
        Self { bytes: [0; FRAME + 0xFF], digits: 0, state: State::Start { is_blank: true }, line: 1, base: 0 }
    }

    /// Takes from the start of `text` what it needs for the next record. When there is none, it took everything and
    /// waits for more. After a mistake it goes on with the next line.
    pub fn next(&mut self, text: &mut &[u8]) -> Option<Result<Record<'_>, Error>> {
        loop {
            let (first, rest) = text.split_first()?;
            *text = rest;
            let line = self.line;
            match self.hear(*first) {
                Ok(None) => {}
                Ok(Some(at)) => return Some(Ok(Record { at, bytes: self.data() })),
                Err(fault) => return Some(Err(Error { line, fault })),
            }
        }
    }

    /// Whether the file was all there.
    pub const fn finish(&self) -> Result<(), Error> {
        match self.state {
            State::Over => Ok(()),
            State::Record => Err(Error { line: self.line, fault: Fault::Short }),
            _ => Err(Error { line: self.line, fault: Fault::NoEnd }),
        }
    }

    /// Gives the address when the record of some data is over.
    fn hear(&mut self, byte: u8) -> Result<Option<u32>, Fault> {
        let before = self.state;
        if byte == b'\n' && before != State::Over {
            self.line += 1;
            self.state = State::Start { is_blank: true };
        }
        match (before, byte) {
            (State::Over | State::Rest, _) | (State::Start { .. }, b' ' | b'\t' | b'\r') => Ok(None),
            (State::Start { is_blank }, b'\n') => is_blank.then_some(None).ok_or(Fault::NotRecord),
            (State::Start { .. }, b':') => {
                self.digits = 0;
                self.state = State::Record;
                Ok(None)
            }
            (State::Start { .. }, _) => {
                self.state = State::Start { is_blank: false };
                Ok(None)
            }
            (State::Record, b'\n') => Err(Fault::Short),
            (State::Record, _) => {
                let Some(digit) = (byte as char).to_digit(16) else {
                    self.state = State::Rest;
                    return Err(if byte == b'\r' { Fault::Short } else { Fault::NotHex });
                };
                let place = &mut self.bytes[self.digits / 2];
                *place = *place << 4 | digit as u8;
                self.digits += 1;
                if self.digits < 2 * FRAME || self.digits < 2 * (FRAME + usize::from(self.bytes[0])) {
                    return Ok(None);
                }
                self.state = State::Rest;
                self.close()
            }
        }
    }

    fn close(&mut self) -> Result<Option<u32>, Fault> {
        let bytes = &self.bytes[..self.digits / 2];
        if bytes.iter().copied().fold(0, u8::wrapping_add) != 0 {
            return Err(Fault::Sum);
        }
        let offset = u16::from_be_bytes([bytes[1], bytes[2]]);
        match (bytes[3], self.data()) {
            (0, []) => Ok(None),
            (0, _) => Ok(Some(self.base + u32::from(offset))),
            (1, _) => {
                self.state = State::Over;
                Ok(None)
            }
            (2, [high, low]) => {
                self.base = u32::from(u16::from_be_bytes([*high, *low])) << 4;
                Ok(None)
            }
            (4, [high, low]) => {
                self.base = u32::from(u16::from_be_bytes([*high, *low])) << 16;
                Ok(None)
            }
            (2 | 4, _) => Err(Fault::Short),
            // Where the program starts. An AVR always starts at 0.
            (3 | 5, _) => Ok(None),
            (kind, _) => Err(Fault::Kind(kind)),
        }
    }

    fn data(&self) -> &[u8] {
        &self.bytes[FRAME - 1..(self.digits / 2).max(FRAME) - 1]
    }
}

impl Writer {
    /// Starts with the byte at this address.
    pub const fn new(at: u32) -> Self {
        Self { at, upper: 0 }
    }

    /// Takes from the start of `bytes` what goes in the next line. None when they are all written.
    ///
    /// A line ends where `bytes` do, so give a multiple of 32 at a time. [`Read`](crate::Read) does. After the last of
    /// them comes [`END`].
    pub fn next(&mut self, bytes: &mut &[u8]) -> Option<Line> {
        if bytes.is_empty() {
            return None;
        }
        let [upper, offset] = [(self.at >> 16) as u16, self.at as u16];
        if upper != self.upper {
            self.upper = upper;
            return Some(Line::new(0, 4, &upper.to_be_bytes()));
        }
        let count = bytes.len().min(PER_LINE).min((1 << 16) - usize::from(offset));
        let (now, later) = bytes.split_at(count);
        *bytes = later;
        self.at += count as u32;
        Some(Line::new(offset, 0, now))
    }
}

impl Line {
    const LONGEST: usize = 2 * (FRAME + PER_LINE) + 3;

    fn new(offset: u16, kind: u8, data: &[u8]) -> Self {
        let [high, low] = offset.to_be_bytes();
        let head = [data.len() as u8, high, low, kind];
        let sum = head.iter().chain(data).copied().fold(0, u8::wrapping_add).wrapping_neg();
        let mut line = Self { text: [b':'; Self::LONGEST], length: 1 };
        for byte in head.iter().chain(data).chain(&[sum]) {
            for digit in [byte >> 4, byte & 0xF] {
                line.push(b"0123456789ABCDEF"[usize::from(digit)]);
            }
        }
        line.push(b'\r');
        line.push(b'\n');
        line
    }

    fn push(&mut self, letter: u8) {
        self.text[self.length] = letter;
        self.length += 1;
    }
}

impl Deref for Line {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.text[..self.length]
    }
}

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.escape_ascii())
    }
}

impl Blocks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes from the start of a record what goes in the block of now. Gives a block when the record goes on in another
    /// one. Call it again until there is none.
    pub fn next(&mut self, record: &mut Record<'_>) -> Option<Block> {
        while !record.bytes.is_empty() {
            let start = record.at - record.at % Block::SIZE as u32;
            if self.now.is_empty() {
                self.now.start = start;
            } else if self.now.start != start {
                return self.finish();
            }
            let from = (record.at - start) as usize;
            let (now, later) = record.bytes.split_at(record.bytes.len().min(Block::SIZE - from));
            self.now.put(from, now);
            *record = Record { at: record.at.saturating_add(now.len() as u32), bytes: later };
        }
        None
    }

    /// The last block, after the last record.
    pub fn finish(&mut self) -> Option<Block> {
        let block = core::mem::take(&mut self.now);
        (!block.is_empty()).then_some(block)
    }
}

impl Default for Block {
    fn default() -> Self {
        Self { start: 0, bytes: [0xFF; Self::SIZE], from: 0, to: 0 }
    }
}

impl Block {
    const SIZE: usize = 256;

    pub const fn at(&self) -> u32 {
        self.start + self.from as u32
    }

    fn is_empty(&self) -> bool {
        self.from == self.to
    }

    fn put(&mut self, from: usize, bytes: &[u8]) {
        let to = from + bytes.len();
        self.bytes[from..to].copy_from_slice(bytes);
        (self.from, self.to) = if self.is_empty() { (from, to) } else { (self.from.min(from), self.to.max(to)) };
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[self.from..self.to]
    }
}
