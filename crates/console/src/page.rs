// SPDX-License-Identifier: GPL-3.0-only

use crate::{pairs::PAIRS, table::Packed};

/// Where a command writes a piece of its answer. What does not fit is lost, so a piece is never larger than
/// [`crate::LONGEST_LINE`].
pub struct Page<'a> {
    bytes: &'a mut [u8],
    length: usize,
}

impl<'a> Page<'a> {
    pub fn new(bytes: &'a mut [u8]) -> Self {
        Self { bytes, length: 0 }
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// How many bytes still fit.
    pub fn room(&self) -> usize {
        self.bytes.len() - self.length
    }

    pub fn written(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// The part that is not written yet, to fill it or to use it for something else meanwhile.
    pub fn spare(&mut self) -> &mut [u8] {
        &mut self.bytes[self.length..]
    }

    /// So many bytes of [`Page::spare`] are part of the answer.
    pub fn keep(&mut self, count: usize) {
        self.length += count.min(self.room());
    }

    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        let count = bytes.len().min(self.room());
        self.spare()[..count].copy_from_slice(&bytes[..count]);
        self.keep(count);
        self
    }

    pub fn text(&mut self, text: &str) -> &mut Self {
        self.raw(text.as_bytes())
    }

    pub fn letter(&mut self, letter: char) -> &mut Self {
        self.text(letter.encode_utf8(&mut [0; 4]))
    }

    pub(crate) fn packed(&mut self, Packed(text): Packed) -> &mut Self {
        let length = PAIRS.read(text, self.spare());
        self.keep(length);
        self
    }

    /// In red, as the shell says that something is wrong.
    pub fn red(&mut self, text: &str) -> &mut Self {
        self.text("\x1b[31m").text(text).text("\x1b[0m")
    }

    /// A text and as many spaces as it takes to be this long.
    pub fn padded(&mut self, text: &str, width: usize) -> &mut Self {
        self.text(text).spaces(width.saturating_sub(text.chars().count()))
    }

    /// The same, with the spaces before it.
    pub fn after_spaces(&mut self, text: &str, width: usize) -> &mut Self {
        self.spaces(width.saturating_sub(text.chars().count())).text(text)
    }

    pub fn spaces(&mut self, count: usize) -> &mut Self {
        for _ in 0..count {
            self.raw(b" ");
        }
        self
    }

    pub fn number(&mut self, number: u64) -> &mut Self {
        self.digits(number, 10, 1)
    }

    pub fn signed(&mut self, number: i64) -> &mut Self {
        if number < 0 {
            self.raw(b"-");
        }
        self.number(number.unsigned_abs())
    }

    /// A number in a base up to 16, with zeros before it up to this many digits.
    pub fn digits(&mut self, number: u64, base: u64, width: usize) -> &mut Self {
        let mut digits = [b'0'; 64];
        let mut left = number;
        let mut first = digits.len();
        while left > 0 && first > 0 {
            first -= 1;
            digits[first] = b"0123456789abcdef"[(left % base) as usize & 15];
            left /= base;
        }
        first = first.min(digits.len().saturating_sub(width));
        self.raw(&digits[first..])
    }

    /// Bytes as `DEADBEEF`.
    pub fn hex(&mut self, bytes: &[u8]) -> &mut Self {
        let digit = |half: u8| b"0123456789ABCDEF"[usize::from(half & 15)];
        for byte in bytes {
            self.raw(&[digit(byte >> 4), digit(*byte)]);
        }
        self
    }
}
