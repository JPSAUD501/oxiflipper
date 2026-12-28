// SPDX-License-Identifier: GPL-3.0-only

//! JSON as people write it: with notes after `//` or between `/*` and `*/`, and with commas that are missing or too
//! many. It is read once, from its start to its end, a piece at a time, so a file never has to be in memory. What is of
//! another kind than it should be is passed over, and its line is kept.

use oxiflipper_kit::Trouble;

use crate::point::Point;

/// As many bytes as Momentum's app takes.
pub const LONGEST: usize = 8191;
/// Nothing on a table is further away, or larger, so no number is too large to work with.
const FURTHEST: f32 = 1_000_000.0;
/// One group in another, and so on.
const DEEPEST: u32 = 32;

/// Gives the bytes from a place on, and says how many.
pub type Source<'a> = &'a mut dyn FnMut(u32, &mut [u8]) -> Result<usize, Trouble>;

/// Why it cannot be read on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    Card(Trouble),
    /// It has more than [`LONGEST`] bytes.
    TooLong,
    /// The line that is not JSON.
    Mistake(u16),
    /// The line with a number that is too large.
    TooLarge(u16),
}

pub struct Json<'a> {
    source: Source<'a>,
    piece: [u8; 128],
    /// How much of the piece there is, and how much of it was read.
    length: usize,
    read: usize,
    /// How much came before the piece.
    before: usize,
    line: u16,
    /// The line of the first thing that was of another kind than it should be.
    first_slip: Option<u16>,
}

/// The start of a text, longer than any that means something here.
#[derive(Default)]
struct Word {
    bytes: [u8; 16],
    length: usize,
    is_cut: bool,
}

impl Word {
    fn push(&mut self, bytes: &[u8]) {
        match self.bytes.get_mut(self.length..self.length + bytes.len()) {
            Some(room) if !self.is_cut => {
                room.copy_from_slice(bytes);
                self.length += bytes.len();
            }
            _ => self.is_cut = true,
        }
    }

    fn start(&self) -> &str {
        self.bytes[..self.length].utf8_chunks().next().map_or("", |chunk| chunk.valid())
    }
}

impl<'a> Json<'a> {
    pub const fn new(source: Source<'a>) -> Self {
        Self { source, piece: [0; _], length: 0, read: 0, before: 0, line: 1, first_slip: None }
    }

    pub const fn first_slip(&self) -> Option<u16> {
        self.first_slip
    }

    pub fn slip(&mut self, line: u16) {
        self.first_slip = self.first_slip.or(Some(line));
    }

    fn mistake<T>(&self) -> Result<T, Stop> {
        Err(Stop::Mistake(self.line))
    }

    /// The next byte, which stays where it is. None is the end.
    fn peek(&mut self) -> Result<Option<u8>, Stop> {
        if self.read == self.length {
            self.before += self.length;
            self.read = 0;
            self.length = (self.source)(self.before as u32, &mut self.piece).map_err(Stop::Card)?;
            if self.before + self.length > LONGEST {
                return Err(Stop::TooLong);
            }
        }
        Ok((self.read < self.length).then(|| self.piece[self.read]))
    }

    fn take(&mut self) -> Result<Option<u8>, Stop> {
        let byte = self.peek()?;
        self.read += usize::from(byte.is_some());
        self.line += u16::from(byte == Some(b'\n'));
        Ok(byte)
    }

    /// Takes the next byte when it is this one.
    fn takes(&mut self, wanted: u8) -> Result<bool, Stop> {
        let is_there = self.peek()? == Some(wanted);
        if is_there {
            self.take()?;
        }
        Ok(is_there)
    }

    /// Goes over all that means nothing, and gives what comes then.
    fn next(&mut self) -> Result<Option<u8>, Stop> {
        loop {
            match self.peek()? {
                Some(b' ' | b'\t' | b'\r' | b'\n' | b',') => _ = self.take()?,
                Some(b'/') => self.note()?,
                other => return Ok(other),
            }
        }
    }

    /// The line on which the next thing starts.
    pub fn next_line(&mut self) -> Result<u16, Stop> {
        self.next()?;
        Ok(self.line)
    }

    fn note(&mut self) -> Result<(), Stop> {
        let line = self.line;
        self.take()?;
        match self.take()? {
            Some(b'/') => while !matches!(self.take()?, None | Some(b'\n')) {},
            Some(b'*') => {
                let mut last = 0;
                loop {
                    match self.take()? {
                        Some(b'/') if last == b'*' => break,
                        Some(byte) => last = byte,
                        None => return Err(Stop::Mistake(line)),
                    }
                }
            }
            _ => return Err(Stop::Mistake(line)),
        }
        Ok(())
    }

    /// Passes over something of another kind. `null` is as if it was not there.
    fn pass<T>(&mut self) -> Result<Option<T>, Stop> {
        let (line, is_null) = (self.next_line()?, self.next()? == Some(b'n'));
        self.skip()?;
        if !is_null {
            self.slip(line);
        }
        Ok(None)
    }

    /// Whether the next thing starts with this. If not it is passed over.
    fn begins(&mut self, start: u8) -> Result<bool, Stop> {
        let is_there = self.next()? == Some(start);
        if is_there {
            self.take()?;
        } else {
            self.pass::<()>()?;
        }
        Ok(is_there)
    }

    /// Gives each key of a group. `each` reads or skips what comes after it. A key that is longer than any we know is
    /// given as the start of it, which is none that we know either.
    pub fn group(&mut self, mut each: impl FnMut(&mut Self, &str) -> Result<(), Stop>) -> Result<bool, Stop> {
        if !self.begins(b'{')? {
            return Ok(false);
        }
        while self.next()? != Some(b'}') {
            let key = self.key()?;
            each(self, key.start())?;
        }
        self.take()?;
        Ok(true)
    }

    fn key(&mut self) -> Result<Word, Stop> {
        let key = self.word()?;
        self.next()?;
        if self.takes(b':')? { Ok(key) } else { self.mistake() }
    }

    /// `each` reads or skips one thing of a list.
    pub fn list(&mut self, mut each: impl FnMut(&mut Self) -> Result<(), Stop>) -> Result<bool, Stop> {
        if !self.begins(b'[')? {
            return Ok(false);
        }
        while self.next()? != Some(b']') {
            each(self)?;
        }
        self.take()?;
        Ok(true)
    }

    /// A key that is there twice counts the first time.
    fn once<T>(
        &mut self,
        into: &mut Option<T>,
        read: impl FnOnce(&mut Self) -> Result<Option<T>, Stop>,
    ) -> Result<(), Stop> {
        if into.is_some() {
            return self.skip();
        }
        *into = read(self)?;
        Ok(())
    }

    pub fn number(&mut self, into: &mut Option<f32>) -> Result<(), Stop> {
        self.once(into, |json| match json.next()? {
            Some(b'-' | b'0'..=b'9') => match json.digits()? {
                number if number.abs() <= FURTHEST => Ok(Some(number)),
                _ => Err(Stop::TooLarge(json.line)),
            },
            _ => json.pass(),
        })
    }

    /// One that is not whole loses what comes after its point.
    pub fn whole(&mut self, into: &mut Option<i16>) -> Result<(), Stop> {
        self.once(into, |json| {
            let line = json.next_line()?;
            let mut number = None;
            json.number(&mut number)?;
            match number {
                Some(number) if number.abs() > f32::from(i16::MAX) => Err(Stop::TooLarge(line)),
                number => Ok(number.map(|number| number as i16)),
            }
        })
    }

    pub fn truth(&mut self, into: &mut Option<bool>) -> Result<(), Stop> {
        self.once(into, |json| match json.next()? {
            Some(b't') => json.literal("true").map(|()| Some(true)),
            Some(b'f') => json.literal("false").map(|()| Some(false)),
            _ => json.pass(),
        })
    }

    /// `read` gets the start of a text, and gives nothing when it means nothing.
    pub fn text<T>(&mut self, into: &mut Option<T>, read: impl FnOnce(&str) -> Option<T>) -> Result<(), Stop> {
        self.once(into, |json| {
            let line = json.next_line()?;
            if json.next()? != Some(b'"') {
                return json.pass();
            }
            let value = read(json.word()?.start());
            if value.is_none() {
                json.slip(line);
            }
            Ok(value)
        })
    }

    /// Two numbers in a list, and nothing else in it.
    pub fn place(&mut self, into: &mut Option<Point>) -> Result<(), Stop> {
        self.once(into, |json| {
            let line = json.next_line()?;
            let (mut numbers, mut count) = ([None; 2], 0);
            json.list(|json| {
                match numbers.get_mut(count) {
                    Some(number) => json.number(number)?,
                    None => json.skip()?,
                }
                count += 1;
                Ok(())
            })?;
            if let ([Some(x), Some(y)], 2) = (numbers, count) {
                return Ok(Some(Point::new(x, y)));
            }
            json.slip(line);
            Ok(None)
        })
    }

    /// Goes over whatever comes next, also when it is a group of lists of groups.
    pub fn skip(&mut self) -> Result<(), Stop> {
        // The last one that is open is the last bit, which is 1 for a list.
        let (mut open, mut depth) = (0_u32, 0);
        loop {
            let is_list = open & 1 == 1;
            let end = if is_list { b']' } else { b'}' };
            if depth > 0 && self.next()? == Some(end) {
                self.take()?;
                (open, depth) = (open >> 1, depth - 1);
            } else {
                if depth > 0 && !is_list {
                    self.key()?;
                }
                match self.next()? {
                    Some(start @ (b'{' | b'[')) if depth < DEEPEST => {
                        self.take()?;
                        (open, depth) = (open << 1 | u32::from(start == b'['), depth + 1);
                    }
                    Some(b'"') => _ = self.word()?,
                    Some(b'-' | b'0'..=b'9') => _ = self.digits()?,
                    Some(b't') => self.literal("true")?,
                    Some(b'f') => self.literal("false")?,
                    Some(b'n') => self.literal("null")?,
                    _ => return self.mistake(),
                }
            }
            if depth == 0 {
                return Ok(());
            }
        }
    }

    /// What is after the first thing means nothing, but it makes the file longer.
    pub fn finish(&mut self) -> Result<(), Stop> {
        while self.peek()?.is_some() {
            self.read = self.length;
        }
        Ok(())
    }

    fn literal(&mut self, word: &str) -> Result<(), Stop> {
        for letter in word.bytes() {
            if !self.takes(letter)? {
                return self.mistake();
            }
        }
        Ok(())
    }

    fn word(&mut self) -> Result<Word, Stop> {
        let line = self.line;
        if !self.takes(b'"')? {
            return self.mistake();
        }
        let mut word = Word::default();
        loop {
            match self.take()? {
                None => return Err(Stop::Mistake(line)),
                Some(b'"') => return Ok(word),
                Some(b'\\') => {
                    let letter = self.escaped()?.ok_or(Stop::Mistake(line))?;
                    word.push(letter.encode_utf8(&mut [0; 4]).as_bytes());
                }
                Some(byte) => word.push(&[byte]),
            }
        }
    }

    /// The letter that a backslash and what is after it stand for.
    fn escaped(&mut self) -> Result<Option<char>, Stop> {
        Ok(Some(match self.take()? {
            Some(b'n') => '\n',
            Some(b't') => '\t',
            Some(b'r') => '\r',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(byte @ (b'"' | b'\\' | b'/')) => byte.into(),
            Some(b'u') => {
                let mut code = 0;
                for _ in 0..4 {
                    let digit = self.take()?.and_then(|byte| char::from(byte).to_digit(16));
                    let Some(digit) = digit else { return Ok(None) };
                    code = code * 16 + digit;
                }
                // One half of a letter that takes two is no letter.
                char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
            }
            _ => return Ok(None),
        }))
    }

    /// A number: whole, with a point, with an exponent, or in base 16 after `0x`. One that is only passed over may be
    /// of any size.
    fn digits(&mut self) -> Result<f32, Stop> {
        let is_negative = self.takes(b'-')?;
        let mut number = Digits::default();
        let mut count = self.run(10, |digit| number.push(digit))?;
        let is_only_zero = count == 1 && number.digits == 0;
        let value = if is_only_zero && matches!(self.peek()?, Some(b'x' | b'X')) {
            self.take()?;
            let mut value = 0.0;
            count = self.run(16, |digit| value = value * 16.0 + digit as f32)?;
            value
        } else {
            if self.takes(b'.')? {
                self.run(10, |digit| number.push_after_point(digit))?;
            }
            if self.takes(b'e')? || self.takes(b'E')? {
                let is_small = self.takes(b'-')?;
                if !is_small {
                    self.takes(b'+')?;
                }
                let mut exponent = 0;
                let digits = self.run(10, |digit| exponent = (exponent * 10 + digit as i32).min(9999))?;
                count = count.min(digits);
                number.exponent += if is_small { -exponent } else { exponent };
            }
            number.value()
        };
        if count == 0 {
            return self.mistake();
        }
        Ok(if is_negative { -value } else { value })
    }

    /// Gives each digit that comes, and says how many there were.
    fn run(&mut self, base: u32, mut each: impl FnMut(u32)) -> Result<usize, Stop> {
        let mut count = 0;
        while let Some(digit) = self.peek()?.and_then(|byte| char::from(byte).to_digit(base)) {
            self.take()?;
            each(digit);
            count += 1;
        }
        Ok(count)
    }
}

/// The first digits of a number as a whole one, and how many places its point is off.
#[derive(Default)]
struct Digits {
    digits: u32,
    exponent: i32,
}

impl Digits {
    fn push(&mut self, digit: u32) {
        // Nine of them are already more than 32 bits of a number with a point can tell apart.
        if self.digits < 100_000_000 {
            self.digits = self.digits * 10 + digit;
        } else {
            self.exponent += 1;
        }
    }

    fn push_after_point(&mut self, digit: u32) {
        self.push(digit);
        self.exponent -= 1;
    }

    /// With up to seven digits and ten places it is the closest that 32 bits have, because the power of ten is exact.
    fn value(&self) -> f32 {
        let mut value = self.digits as f32;
        let mut left = self.exponent.unsigned_abs();
        while left > 0 && value > 0.0 && value.is_finite() {
            let places = left.min(10);
            let power = (0..places).fold(1.0, |power, _| power * 10.0);
            value = if self.exponent < 0 { value / power } else { value * power };
            left -= places;
        }
        value
    }
}

#[cfg(test)]
pub mod tests {
    use super::Trouble;

    /// A file with these bytes.
    pub fn of(bytes: &[u8]) -> impl FnMut(u32, &mut [u8]) -> Result<usize, Trouble> {
        |from, piece| {
            let rest = &bytes[from as usize..];
            let count = rest.len().min(piece.len());
            piece[..count].copy_from_slice(&rest[..count]);
            Ok(count)
        }
    }
}
