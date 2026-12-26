// SPDX-License-Identifier: GPL-3.0-only

use core::{iter, ops::Range};

use crate::Damaged;

/// What a stream of heatshrink says next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Byte(u8),
    /// So many bytes from so far back come again. The first of them can be among the last. Before the first byte of all
    /// there are zeros.
    Copy {
        back: usize,
        count: usize,
    },
}

/// Reads a stream of heatshrink: a bit that says whether a byte follows, or how far back to copy from and how much.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    window: u32,
    ahead: u32,
    /// The lowest `held` are still to be read, from the highest of them on.
    bits: u64,
    held: u32,
}

impl Tokens {
    /// What upstream packs its pictures with (**Read** in `lib/toolbox/compress.c`).
    pub const OF_PICTURES: Self = Self { window: 8, ahead: 4, bits: 0, held: 0 };

    /// How many bits say how far back a copy is, and how many say how long it is. None is what no packer makes.
    pub fn new(window: u8, ahead: u8) -> Option<Self> {
        let is_known = (4..=15).contains(&window) && (3..window).contains(&ahead);
        is_known.then_some(Self { window: window.into(), ahead: ahead.into(), bits: 0, held: 0 })
    }

    /// Takes no more of the bytes than it needs. None is that there were not enough, and it goes on with the next ones.
    pub fn next(&mut self, bytes: &mut (impl Iterator<Item = u8> + ?Sized)) -> Option<Token> {
        loop {
            let is_byte = self.held > 0 && self.bits >> (self.held - 1) & 1 == 1;
            if self.held >= if is_byte { 9 } else { 1 + self.window + self.ahead } {
                self.take(1);
                return Some(if is_byte {
                    Token::Byte(self.take(8) as u8)
                } else {
                    Token::Copy { back: self.take(self.window) + 1, count: self.take(self.ahead) + 1 }
                });
            }
            self.bits = self.bits << 8 | u64::from(bytes.next()?);
            self.held += 8;
        }
    }

    fn take(&mut self, count: u32) -> usize {
        self.held -= count;
        (self.bits >> self.held) as usize & ((1 << count) - 1)
    }

    /// It has neither a length nor a sum. What is left over only fills the last byte.
    fn is_over(&self) -> bool {
        self.held < 8
    }
}

/// Unpacks a stream of heatshrink that has nothing before it, with a window of any size. A [`Memory`](crate::Memory) is
/// not needed.
#[derive(Clone, Debug)]
pub struct Heatshrink {
    tokens: Tokens,
    /// What is still to be copied: how far back, and how much.
    copy: (usize, usize),
    /// Where the next byte goes in the window.
    at: usize,
    /// How much of the window has something in it.
    filled: usize,
}

impl Heatshrink {
    pub const fn new(tokens: Tokens) -> Self {
        Self { tokens, copy: (0, 0), at: 0, filled: 0 }
    }

    /// Takes from the start of `input` what it needs for the next bytes. When it gives none, it took everything.
    ///
    /// The window keeps what was unpacked last, so it is the same one every time. It is as long as the furthest copy: 256
    /// bytes for [`Tokens::OF_PICTURES`]. A copy from further back than it goes is an error.
    pub fn next<'w>(&mut self, input: &mut &[u8], window: &'w mut [u8]) -> Result<&'w [u8], Damaged> {
        let new = self.step(input, window, window.len())?;
        Ok(&window[new])
    }

    /// Nothing more comes. Says whether that was all of it.
    pub fn finish(&self) -> Result<(), Damaged> {
        if self.copy.1 == 0 && self.tokens.is_over() { Ok(()) } else { Err(Damaged) }
    }

    /// Where the new bytes are in the window, `most` of them.
    pub(crate) fn step(&mut self, input: &mut &[u8], window: &mut [u8], most: usize) -> Result<Range<usize>, Damaged> {
        let start = self.at;
        if start >= window.len() {
            return Err(Damaged);
        }
        let end = window.len().min(start + most);
        let mut bytes = iter::from_fn(|| input.split_off_first().copied());
        while self.at < end {
            if let (back, left @ 1..) = self.copy {
                window[self.at] = if back > self.filled {
                    0
                } else if back <= self.at {
                    window[self.at - back]
                } else {
                    window[self.at + window.len() - back]
                };
                self.copy.1 = left - 1;
            } else {
                match self.tokens.next(&mut bytes) {
                    Some(Token::Byte(byte)) => window[self.at] = byte,
                    Some(Token::Copy { back, count }) if back <= window.len() => {
                        self.copy = (back, count);
                        continue;
                    }
                    Some(Token::Copy { .. }) => return Err(Damaged),
                    None => break,
                }
            }
            self.at += 1;
            self.filled = window.len().min(self.filled + 1);
        }
        let new = start..self.at;
        self.at %= window.len();
        Ok(new)
    }
}

/// Packs bytes that are in memory whole, for [`Tokens::OF_PICTURES`].
pub(crate) struct Packer<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The lowest `count` are still to be given, from the highest of them on.
    bits: u32,
    count: u32,
}

impl<'a> Packer<'a> {
    const WINDOW: usize = 1 << Tokens::OF_PICTURES.window;
    const AHEAD: usize = 1 << Tokens::OF_PICTURES.ahead;
    /// A copy takes 13 bits and a byte takes 9, so a single byte is never copied.
    const LEAST: usize = 2;

    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0, bits: 0, count: 0 }
    }

    /// How far back the longest copy is, and how long it is. Of two that are as long it is the nearest.
    fn copy(&self) -> Option<(usize, usize)> {
        let most = Self::AHEAD.min(self.bytes.len() - self.at);
        // Before the first byte there is a window of zeros.
        let before = |at: usize, back| at.checked_sub(back).map_or(0, |at| self.bytes[at]);
        let mut best = (0, Self::LEAST - 1);
        for back in 1..=Self::WINDOW {
            let ahead = self.at..self.at + most;
            let length = ahead.take_while(|at| before(*at, back) == self.bytes[*at]).count();
            if length > best.1 {
                best = (back, length);
            }
        }
        (best.0 > 0).then_some(best)
    }

    fn push(&mut self, bits: u32, count: u32) {
        self.bits = self.bits << count | bits;
        self.count += count;
    }
}

impl Iterator for Packer<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.count < 8 && self.at < self.bytes.len() {
            if let Some((back, length)) = self.copy() {
                let Tokens { window, ahead, .. } = Tokens::OF_PICTURES;
                self.push((back as u32 - 1) << ahead | (length as u32 - 1), 1 + window + ahead);
                self.at += length;
            } else {
                self.push(1 << 8 | u32::from(self.bytes[self.at]), 9);
                self.at += 1;
            }
        }
        if self.count == 0 {
            return None;
        }
        // The last byte ends with zeros.
        self.push(0, 8_u32.saturating_sub(self.count));
        self.count -= 8;
        Some((self.bits >> self.count) as u8)
    }
}
