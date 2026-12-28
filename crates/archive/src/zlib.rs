// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::Adler32;

use crate::{Damaged, inflate::Inflate};

/// Unpacks a stream of zlib (RFC 1950), which is what a PNG has its rows in.
///
/// The window is as for an [`Unpacker`](crate::Unpacker): the same one until the end, and of any size that the stream does
/// not copy from further back than.
pub struct Zlib {
    part: Part,
    /// The bytes of its head or of its sum that came until now.
    seen: u32,
    count: u8,
    sum: Adler32,
    /// Where the next byte goes in the window.
    at: usize,
    inflate: Inflate,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Head,
    Body,
    Sum,
    Over,
}

/// Why a stream does not go on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZlibFault {
    Damaged,
    /// It copies from further back than the window goes. With a larger one it can be begun again.
    NoRoom,
}

impl Default for Zlib {
    fn default() -> Self {
        Self::new()
    }
}

impl Zlib {
    pub const fn new() -> Self {
        Self { part: Part::Head, seen: 0, count: 0, sum: Adler32::new(), at: 0, inflate: Inflate::new() }
    }

    /// Takes from the start of `input` what it needs for the next bytes. When it gives none, it took everything, or it is
    /// over and leaves what comes after it.
    pub fn next<'w>(&mut self, input: &mut &[u8], window: &'w mut [u8]) -> Result<&'w [u8], ZlibFault> {
        const HAS_DICTIONARY: u32 = 0x20;
        loop {
            match self.part {
                Part::Over => return Ok(&[]),
                Part::Body => {
                    let from = self.at;
                    if from >= window.len() {
                        return Err(ZlibFault::NoRoom);
                    }
                    let count = self.inflate.step(input, window, from..window.len()).map_err(|Damaged| {
                        if self.inflate.past(window).is_some() { ZlibFault::NoRoom } else { ZlibFault::Damaged }
                    })?;
                    self.at = (from + count) % window.len();
                    if self.inflate.is_over() {
                        (self.part, self.seen, self.count) = (Part::Sum, 0, 0);
                    }
                    if count > 0 {
                        self.sum.add(&window[from..from + count]);
                        return Ok(&window[from..from + count]);
                    }
                    if self.part == Part::Body {
                        return Ok(&[]);
                    }
                }
                Part::Head | Part::Sum => {
                    let Some(byte) = self.inflate.left_over().or_else(|| input.split_off_first().copied()) else {
                        return Ok(&[]);
                    };
                    (self.seen, self.count) = (self.seen << 8 | u32::from(byte), self.count + 1);
                    self.part = match (self.part, self.count) {
                        (Part::Head, 2) => {
                            let is_deflate = self.seen >> 8 & 15 == 8 && self.seen.is_multiple_of(31);
                            if !is_deflate || self.seen & HAS_DICTIONARY != 0 {
                                return Err(ZlibFault::Damaged);
                            }
                            Part::Body
                        }
                        (Part::Sum, 4) if self.seen == self.sum.sum() => Part::Over,
                        (Part::Sum, 4) => return Err(ZlibFault::Damaged),
                        (part, _) => part,
                    };
                }
            }
        }
    }

    /// After [`ZlibFault::NoRoom`], for who kept what was in the window before: how far back the copy is from, counted from
    /// the end of all that came, and how many bytes of it [`Zlib::give`] takes next.
    pub fn wants(&self, window: &[u8]) -> Option<(usize, usize)> {
        self.inflate.past(window).map(|(back, count)| (back, count.min(window.len() - self.at)))
    }

    /// Goes on with the start of what [`Zlib::wants`]. The bytes are the next ones, as those of [`Zlib::next`].
    pub fn give(&mut self, bytes: &[u8], window: &mut [u8]) {
        for (place, byte) in window[self.at..].iter_mut().zip(bytes) {
            *place = *byte;
        }
        self.sum.add(bytes);
        self.inflate.came(bytes.len());
        self.at = (self.at + bytes.len()) % window.len().max(1);
    }

    /// Whether all of it came, with the sum at its end.
    pub fn is_over(&self) -> bool {
        self.part == Part::Over
    }
}
