// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};

use crate::{Decimal, decimal::digits};

/// What is before the colon of a line: a word, or whatever a format can display, such as "Page 12".
pub trait Key: Display {
    fn write(&self, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{self}")
    }
}

/// Most keys are a word. What `core` has to display one is a kilobyte in a program that has no other use for it.
impl Key for &str {
    fn write(&self, out: &mut dyn Write) -> fmt::Result {
        out.write_str(self)
    }
}

/// A line to write.
#[derive(Clone, Copy, Debug)]
pub enum Line<'a, K = &'a str> {
    Field(K, Data<'a>),
    Comment(&'a str),
    Empty,
}

/// What to write after the colon.
#[derive(Clone, Copy, Debug)]
pub enum Data<'a> {
    /// The end of a line inside of it becomes a space, so that no name can write a line of its own.
    Text(&'a str),
    Number(u32),
    Signed(i32),
    /// None is `nan`, as in [`Value::decimals`](crate::Value::decimals).
    Decimal(Option<Decimal>),
    Switch(bool),
    /// 16 digits.
    Hex(u64),
    Numbers(&'a [u32]),
    SignedNumbers(&'a [i32]),
    Bytes(&'a [u8]),
    /// Four bytes that are nowhere else, such as those of a number.
    FourBytes([u8; 4]),
    EightBytes([u8; 8]),
    /// Whatever else is a list, such as bytes of which some are not known.
    Items(&'a dyn Items),
    /// Only this one of a list, for a line that is made of several things. The list has all the lines of its kind, because a
    /// line cannot keep what it is made of.
    Item(&'a dyn Items, usize),
}

/// A list that a format writes in its own way, with a space between two.
pub trait Items {
    fn count(&self) -> usize;
    /// Writes one of them. It is asked again for the same one when there was no room for all of it.
    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result;
}

/// Not asked of whoever has a list: through the `dyn`, the firmware would then carry the `Debug` of each of them.
impl fmt::Debug for dyn Items + '_ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (0..self.count()).try_for_each(|at| {
            f.write_str(if at == 0 { "" } else { " " })?;
            self.write(at, f)
        })
    }
}

/// Turns lines into text, in pieces of any size. It keeps none of the text, so a line can be as long as it wants.
#[derive(Debug)]
pub struct Writer<I: Iterator> {
    lines: I,
    now: Option<I::Item>,
    /// Which piece of the line comes next: the key, each item, the end.
    step: usize,
    /// How much of that piece was already written.
    skip: usize,
}

impl<'a, K: Key, I: Iterator<Item = Line<'a, K>>> Writer<I> {
    pub fn new(lines: impl IntoIterator<IntoIter = I>) -> Self {
        let mut lines = lines.into_iter();
        let now = lines.next();
        Self { lines, now, step: 0, skip: 0 }
    }

    /// Writes the text that comes next at the start of `out`, and says how much. The text is over when it is none.
    pub fn fill(&mut self, out: &mut [u8]) -> usize {
        let mut written = 0;
        while let Some(line) = &self.now
            && written < out.len()
        {
            let mut window = Window { out: &mut out[written..], skip: self.skip, length: 0 };
            // It has no error of its own, and what does not fit is only counted.
            let _ = line.write(self.step, &mut window);
            let end = window.skip + window.out.len();
            if window.length > end {
                self.skip = end;
                return out.len();
            }
            written += window.length - window.skip;
            self.skip = 0;
            self.step += 1;
            if self.step == line.steps() {
                self.step = 0;
                self.now = self.lines.next();
            }
        }
        written
    }
}

impl<K: Key> Line<'_, K> {
    fn steps(&self) -> usize {
        match self {
            Self::Field(_, data) => data.count() + 2,
            Self::Comment(_) | Self::Empty => 1,
        }
    }

    fn write(&self, step: usize, out: &mut Window<'_>) -> fmt::Result {
        match self {
            Self::Field(key, _) if step == 0 => {
                key.write(out)?;
                out.write_str(": ")
            }
            Self::Field(_, data) if step <= data.count() => {
                out.write_str(if step == 1 { "" } else { " " })?;
                data.write(step - 1, out)
            }
            // The space is there even when nothing follows it, as upstream has it.
            Self::Comment(text) => {
                out.write_str("# ")?;
                one_line(text, out)?;
                out.write_str("\n")
            }
            Self::Field(..) | Self::Empty => out.write_str("\n"),
        }
    }
}

impl Data<'_> {
    fn count(&self) -> usize {
        match self {
            Self::Numbers(numbers) => numbers.len(),
            Self::SignedNumbers(numbers) => numbers.len(),
            Self::Bytes(bytes) => bytes.len(),
            Self::FourBytes(bytes) => bytes.len(),
            Self::EightBytes(bytes) => bytes.len(),
            Self::Items(items) => items.count(),
            Self::Text(_)
            | Self::Number(_)
            | Self::Signed(_)
            | Self::Decimal(_)
            | Self::Switch(_)
            | Self::Hex(_)
            | Self::Item(..) => 1,
        }
    }

    fn write(&self, at: usize, out: &mut Window<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => one_line(text, out),
            Self::Number(number) => digits((*number).into(), false, 0, out),
            Self::Signed(number) => signed(*number, out),
            Self::Decimal(Some(number)) => number.write(out),
            Self::Decimal(None) => out.write_str("nan"),
            Self::Switch(is_on) => out.write_str(if *is_on { "true" } else { "false" }),
            Self::Hex(number) => number.to_be_bytes().into_iter().try_for_each(|byte| write_hex(byte, out)),
            Self::Numbers(numbers) => digits(numbers[at].into(), false, 0, out),
            Self::SignedNumbers(numbers) => signed(numbers[at], out),
            Self::Bytes(bytes) => write_hex(bytes[at], out),
            Self::FourBytes(bytes) => write_hex(bytes[at], out),
            Self::EightBytes(bytes) => write_hex(bytes[at], out),
            Self::Items(items) => items.write(at, out),
            Self::Item(items, at) => items.write(*at, out),
        }
    }
}

fn signed(number: i32, out: &mut Window<'_>) -> fmt::Result {
    digits(number.unsigned_abs().into(), number < 0, 0, out)
}

/// A byte as the format has it, with both of its digits.
pub fn write_hex(byte: u8, out: &mut dyn Write) -> fmt::Result {
    let digit = |four: u8| char::from(b"0123456789ABCDEF"[usize::from(four)]);
    out.write_char(digit(byte >> 4))?;
    out.write_char(digit(byte & 0xf))
}

fn one_line(text: &str, out: &mut Window<'_>) -> fmt::Result {
    let mut lines = text.split(['\n', '\r']);
    out.write_str(lines.next().unwrap_or_default())?;
    lines.try_for_each(|line| {
        out.write_str(" ")?;
        out.write_str(line)
    })
}

/// Takes the part of a text that there is room for, from a place on, and only counts the rest.
struct Window<'a> {
    out: &'a mut [u8],
    skip: usize,
    length: usize,
}

impl Write for Window<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let new = text.as_bytes().get(self.skip.saturating_sub(self.length)..).unwrap_or_default();
        let start = self.length.saturating_sub(self.skip);
        if let Some(room) = self.out.get_mut(start..) {
            let fits = new.len().min(room.len());
            room[..fits].copy_from_slice(&new[..fits]);
        }
        self.length += text.len();
        Ok(())
    }
}
