// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::Damaged;

/// How many symbols a block can have: the letters, its end and the lengths of copies, and how far back those are from.
const LETTERS: usize = 288;
const BACKS: usize = 32;
/// The symbol that ends a block. Those after it are lengths.
const END: u16 = 256;
/// The order in which the lengths of the codes for lengths come.
const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Unpacks a stream of deflate (RFC 1951). It takes about 1.2 KB beside the window, where a decoder that looks its codes up
/// in tables takes 10. The price is that it reads a code bit by bit.
pub(crate) struct Inflate {
    /// The lowest `held` are still to be read, from the lowest of them on.
    bits: u32,
    held: u32,
    now: Now,
    is_last: bool,
    /// How long the code of each symbol of this block is, while they come.
    lengths: [u8; LETTERS + BACKS],
    letters: Codes<LETTERS>,
    backs: Codes<BACKS>,
    /// How much of the window has something in it.
    filled: usize,
}

/// What comes next. Nothing here takes more than [`LEAST`] bits.
#[derive(Clone, Copy)]
enum Now {
    Block,
    StoredSize,
    StoredCheck(u16),
    Stored(u16),
    Counts,
    /// So many of the lengths for `letters` came, and there are `all` symbols in the block.
    LengthCodes {
        letters: u16,
        all: u16,
        codes: u8,
        at: u8,
    },
    Lengths {
        letters: u16,
        all: u16,
        at: u16,
    },
    Letter,
    Back {
        count: u16,
    },
    BackMore {
        count: u16,
        symbol: u16,
    },
    Copy {
        back: u16,
        count: u16,
    },
    Over,
}

/// So many bits are there as long as the input is not over.
const LEAST: u32 = 25;

/// Codes that are given by their lengths alone.
struct Codes<const MOST: usize> {
    /// How many there are of each length.
    counts: [u16; 16],
    /// In the order of their codes.
    symbols: [u16; MOST],
}

impl<const MOST: usize> Codes<MOST> {
    const fn new() -> Self {
        Self { counts: [0; 16], symbols: [0; MOST] }
    }

    fn set(&mut self, lengths: &[u8]) -> Result<(), Damaged> {
        self.counts = [0; 16];
        for length in lengths {
            self.counts[usize::from(length & 15)] += 1;
        }
        let used = lengths.len() - usize::from(self.counts[0]);
        self.counts[0] = 0;
        let mut left = 1_i32;
        let mut starts = [0; 16];
        for length in 1..16 {
            left = left * 2 - i32::from(self.counts[length]);
            if left < 0 {
                return Err(Damaged);
            }
            starts[length] = starts[length - 1] + self.counts[length - 1];
        }
        // Codes that nobody uses are only fine where there is a single one, or none.
        if left > 0 && used > usize::from(self.counts[1]) {
            return Err(Damaged);
        }
        for (symbol, length) in lengths.iter().enumerate().filter(|(_, length)| **length > 0) {
            let start = &mut starts[usize::from(length & 15)];
            self.symbols[usize::from(*start)] = symbol as u16;
            *start += 1;
        }
        Ok(())
    }

    /// The symbol, and how many bits its code has. None is that there are not enough.
    fn find(&self, bits: u32, held: u32) -> Result<Option<(u16, u32)>, Damaged> {
        let (mut code, mut first, mut before) = (0, 0, 0);
        for (length, count) in self.counts.iter().enumerate().skip(1) {
            if length as u32 > held {
                return Ok(None);
            }
            code |= bits >> (length - 1) & 1;
            let count = u32::from(*count);
            if code < first + count {
                return Ok(Some((self.symbols[(before + code - first) as usize], length as u32)));
            }
            before += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Damaged)
    }
}

impl Inflate {
    pub(crate) const fn new() -> Self {
        Self {
            bits: 0,
            held: 0,
            now: Now::Block,
            is_last: false,
            lengths: [0; LETTERS + BACKS],
            letters: Codes::new(),
            backs: Codes::new(),
            filled: 0,
        }
    }

    pub(crate) const fn is_over(&self) -> bool {
        matches!(self.now, Now::Over)
    }

    /// How far back the copy is from, and how long, when what stopped it is one from before the window, and not one from
    /// before the first byte.
    pub(crate) fn past(&self, window: &[u8]) -> Option<(usize, usize)> {
        match self.now {
            Now::Copy { back, count: count @ 1.. }
                if usize::from(back) > window.len() && self.filled == window.len() =>
            {
                Some((back.into(), count.into()))
            }
            _ => None,
        }
    }

    /// So much of that copy is in the window now.
    pub(crate) fn came(&mut self, bytes: usize) {
        if let Now::Copy { count, .. } = &mut self.now {
            *count = count.saturating_sub(bytes as u16);
        }
    }

    /// A byte that was taken and belongs to what comes after the stream.
    pub(crate) fn left_over(&mut self) -> Option<u8> {
        self.take(self.held % 8);
        self.take(8).map(|byte| byte as u8)
    }

    fn take(&mut self, count: u32) -> Option<u32> {
        let bits = self.bits & ((1 << count) - 1);
        self.held = self.held.checked_sub(count)?;
        self.bits = self.bits.checked_shr(count).unwrap_or(0);
        Some(bits)
    }

    fn fill(&mut self, input: &mut &[u8]) {
        while self.held < LEAST
            && let Some(byte) = input.split_off_first()
        {
            self.bits |= u32::from(*byte) << self.held;
            self.held += 8;
        }
    }

    /// Puts what comes next in this place of the window, and says how much. When that is nothing it took everything, or it is
    /// over.
    pub(crate) fn step(&mut self, input: &mut &[u8], window: &mut [u8], place: Range<usize>) -> Result<usize, Damaged> {
        let mut to = place.start;
        while to < place.end {
            if !matches!(self.now, Now::Stored(_)) {
                self.fill(input);
            }
            match self.now {
                Now::Over => break,
                Now::Letter => {
                    let Some((symbol, used)) = self.letters.find(self.bits, self.held)? else { break };
                    if let Ok(letter) = u8::try_from(symbol) {
                        self.take(used);
                        window[to] = letter;
                        to += 1;
                        self.filled = window.len().min(self.filled + 1);
                    } else if symbol == END {
                        self.take(used);
                        self.now = if self.is_last { Now::Over } else { Now::Block };
                    } else {
                        let (least, more) = length_of(symbol - END - 1).ok_or(Damaged)?;
                        if self.held < used + more {
                            break;
                        }
                        self.take(used);
                        let count = least + self.take(more).unwrap_or(0) as u16;
                        self.now = Now::Back { count };
                    }
                }
                Now::Copy { count: 0, .. } => self.now = Now::Letter,
                Now::Copy { back, count } => {
                    let far = usize::from(back);
                    if far > self.filled {
                        // What came before it is given first.
                        if to > place.start {
                            break;
                        }
                        return Err(Damaged);
                    }
                    let now = usize::from(count).min(place.end - to);
                    for to in to..to + now {
                        window[to] = window[if far <= to { to - far } else { to + window.len() - far }];
                    }
                    to += now;
                    self.filled = window.len().min(self.filled + now);
                    self.now = Now::Copy { back, count: count - now as u16 };
                }
                Now::Stored(0) => self.now = if self.is_last { Now::Over } else { Now::Block },
                Now::Stored(left) => {
                    // Some of them are among the bits.
                    let now = if let Some(byte) = self.take(8) {
                        window[to] = byte as u8;
                        1
                    } else {
                        let count = usize::from(left).min(place.end - to).min(input.len());
                        let (now, later) = input.split_at(count);
                        window[to..to + count].copy_from_slice(now);
                        *input = later;
                        count
                    };
                    if now == 0 {
                        break;
                    }
                    to += now;
                    self.filled = window.len().min(self.filled + now);
                    self.now = Now::Stored(left - now as u16);
                }
                _ => {
                    let Some(next) = self.next()? else { break };
                    self.now = next;
                }
            }
        }
        Ok(to - place.start)
    }

    /// Reads what gives no bytes. None is that there are not enough bits.
    fn next(&mut self) -> Result<Option<Now>, Damaged> {
        Ok(Some(match self.now {
            Now::Block => {
                let Some(bits) = self.take(3) else { return Ok(None) };
                self.is_last = bits & 1 == 1;
                match bits >> 1 {
                    0 => {
                        self.take(self.held % 8);
                        Now::StoredSize
                    }
                    1 => {
                        let lengths = &mut self.lengths;
                        lengths[..144].fill(8);
                        lengths[144..256].fill(9);
                        lengths[256..280].fill(7);
                        lengths[280..LETTERS].fill(8);
                        lengths[LETTERS..].fill(5);
                        self.begin(LETTERS, LETTERS + BACKS)?
                    }
                    2 => Now::Counts,
                    _ => return Err(Damaged),
                }
            }
            Now::StoredSize => {
                let Some(size) = self.take(16) else { return Ok(None) };
                Now::StoredCheck(size as u16)
            }
            Now::StoredCheck(size) => {
                let Some(check) = self.take(16) else { return Ok(None) };
                if check as u16 != !size {
                    return Err(Damaged);
                }
                Now::Stored(size)
            }
            Now::Counts => {
                let Some(bits) = self.take(14) else { return Ok(None) };
                let letters = (bits & 31) as u16 + 257;
                let backs = (bits >> 5 & 31) as u16 + 1;
                if letters > 286 || backs > 30 {
                    return Err(Damaged);
                }
                self.lengths[..ORDER.len()].fill(0);
                Now::LengthCodes { letters, all: letters + backs, codes: (bits >> 10) as u8 + 4, at: 0 }
            }
            Now::LengthCodes { letters, all, codes, at } if at < codes => {
                let Some(length) = self.take(3) else { return Ok(None) };
                self.lengths[usize::from(ORDER[usize::from(at)])] = length as u8;
                Now::LengthCodes { letters, all, codes, at: at + 1 }
            }
            Now::LengthCodes { letters, all, .. } => {
                // The other codes have their place free until all lengths are there.
                self.letters.set(&self.lengths[..ORDER.len()])?;
                Now::Lengths { letters, all, at: 0 }
            }
            Now::Lengths { letters, all, at } if at < all => {
                let Some((symbol, used)) = self.letters.find(self.bits, self.held)? else { return Ok(None) };
                let (least, more) = match symbol {
                    0..16 => (1, 0),
                    16 => (3, 2),
                    17 => (3, 3),
                    _ => (11, 7),
                };
                if self.held < used + more {
                    return Ok(None);
                }
                self.take(used);
                let count = least + self.take(more).unwrap_or(0) as u16;
                let place = usize::from(at);
                let length = match symbol {
                    0..16 => symbol as u8,
                    16 => *place.checked_sub(1).and_then(|before| self.lengths.get(before)).ok_or(Damaged)?,
                    _ => 0,
                };
                let end = at + count;
                if end > all {
                    return Err(Damaged);
                }
                self.lengths[place..usize::from(end)].fill(length);
                Now::Lengths { letters, all, at: end }
            }
            Now::Lengths { letters, all, .. } => self.begin(letters.into(), all.into())?,
            Now::Back { count } => {
                let Some((symbol, used)) = self.backs.find(self.bits, self.held)? else { return Ok(None) };
                self.take(used);
                Now::BackMore { count, symbol }
            }
            Now::BackMore { count, symbol } => {
                let (least, more) = back_of(symbol).ok_or(Damaged)?;
                let Some(more) = self.take(more) else { return Ok(None) };
                Now::Copy { back: least + more as u16, count }
            }
            now @ (Now::Letter | Now::Copy { .. } | Now::Stored(_) | Now::Over) => now,
        }))
    }

    /// All lengths are there.
    fn begin(&mut self, letters: usize, all: usize) -> Result<Now, Damaged> {
        // Without an end the block has none.
        if self.lengths[usize::from(END)] == 0 {
            return Err(Damaged);
        }
        self.letters.set(&self.lengths[..letters])?;
        self.backs.set(&self.lengths[letters..all])?;
        Ok(Now::Letter)
    }
}

/// The shortest copy that one of these symbols is for, and how many bits say how much longer it is.
fn length_of(symbol: u16) -> Option<(u16, u32)> {
    match symbol {
        0..8 => Some((3 + symbol, 0)),
        8..28 => {
            let more = symbol / 4 - 1;
            Some((3 + ((4 + symbol % 4) << more), more.into()))
        }
        28 => Some((258, 0)),
        _ => None,
    }
}

/// The same for how far back it is from.
fn back_of(symbol: u16) -> Option<(u16, u32)> {
    match symbol {
        0..4 => Some((1 + symbol, 0)),
        4..30 => {
            let more = symbol / 2 - 1;
            Some((1 + ((2 + symbol % 2) << more), more.into()))
        }
        _ => None,
    }
}
