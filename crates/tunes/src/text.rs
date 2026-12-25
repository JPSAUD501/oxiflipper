// SPDX-License-Identifier: GPL-3.0-only

use crate::{Read, Trouble};

/// A file, byte by byte. It is asked for a piece at a time.
pub struct Text<'a, 'b, E> {
    read: &'a mut Read<'b, E>,
    piece: [u8; 64],
    length: usize,
    from: u32,
    at: usize,
    /// The text is over where the line is, and not the file.
    is_line: bool,
}

impl<'a, 'b, E> Text<'a, 'b, E> {
    pub fn new(read: &'a mut Read<'b, E>, from: u32, is_line: bool) -> Self {
        Self { read, piece: [0; 64], length: 0, from, at: 0, is_line }
    }

    pub fn place(&self) -> u32 {
        self.from.saturating_add(self.at as u32)
    }

    /// None is the end.
    pub fn peek(&mut self) -> Result<Option<u8>, Trouble<E>> {
        if self.at == self.length {
            (self.from, self.at, self.length) = (self.place(), 0, 0);
            let count = (self.read)(self.from, &mut self.piece).map_err(Trouble::Source)?;
            self.length = count.min(self.piece.len());
        }
        let byte = self.piece[..self.length].get(self.at).copied();
        Ok(byte.filter(|byte| !self.is_line || *byte != b'\n'))
    }

    pub fn next(&mut self) -> Result<Option<u8>, Trouble<E>> {
        let byte = self.peek()?;
        self.at += usize::from(byte.is_some());
        Ok(byte)
    }

    pub fn take(&mut self, wanted: u8) -> Result<bool, Trouble<E>> {
        let is_there = self.peek()? == Some(wanted);
        self.at += usize::from(is_there);
        Ok(is_there)
    }

    /// Goes on for as long as the bytes are like this, and says how many there were.
    pub fn skip(&mut self, is_skipped: impl Fn(u8) -> bool) -> Result<u32, Trouble<E>> {
        let mut count: u32 = 0;
        while self.peek()?.is_some_and(&is_skipped) {
            self.at += 1;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    pub fn skip_space(&mut self) -> Result<(), Trouble<E>> {
        self.skip(|byte| byte.is_ascii_whitespace()).map(drop)
    }

    /// Zero when there is none.
    pub fn number(&mut self) -> Result<u32, Trouble<E>> {
        let mut number: u32 = 0;
        while let Some(digit @ b'0'..=b'9') = self.peek()? {
            self.at += 1;
            number = number.saturating_mul(10).saturating_add(u32::from(digit - b'0'));
        }
        Ok(number)
    }
}
