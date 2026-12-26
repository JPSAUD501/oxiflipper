// SPDX-License-Identifier: GPL-3.0-only

//! Unpacks what deflate packed, as RFC 1951 has it, in pieces of any size. It is here because of its memory: 2 KB of
//! tables where others have 10, and nothing on the stack.

use crate::{Damaged, unpack::WINDOW};

/// The most bits of a code.
const LONGEST: usize = 15;

/// Which bits stand for which symbol. Codes of one length follow each other, and so do their symbols.
struct Codes<const QUICK: usize, const SYMBOLS: usize> {
    /// For the bits that come next, a symbol and how long its code is, or 0 when the code is longer than that.
    quick: [u16; QUICK],
    counts: [u16; LONGEST + 1],
    symbols: [u16; SYMBOLS],
}

impl<const QUICK: usize, const SYMBOLS: usize> Codes<QUICK, SYMBOLS> {
    const EMPTY: Self = Self { quick: [0; QUICK], counts: [0; LONGEST + 1], symbols: [0; SYMBOLS] };

    /// From the length of the code of each symbol, 0 for one that does not come.
    fn make(&mut self, lengths: &[u8]) -> Result<(), Damaged> {
        make(&mut self.quick, &mut self.counts, &mut self.symbols, lengths)
    }

    /// The symbol that comes next, and how many bits it takes. None when more of them have to come first.
    fn find(&self, bits: u64, held: u32) -> Result<Option<(usize, u32)>, Damaged> {
        find(&self.quick, &self.counts, &self.symbols, bits, held)
    }
}

// Apart, so that a program has them once for tables of both sizes.

fn make(
    quick: &mut [u16],
    counts: &mut [u16; LONGEST + 1],
    symbols: &mut [u16],
    lengths: &[u8],
) -> Result<(), Damaged> {
    *counts = [0; LONGEST + 1];
    for length in lengths {
        counts[usize::from(*length)] += 1;
    }
    counts[0] = 0;
    let (mut free, mut starts) = (1_i32, [0; LONGEST + 1]);
    for length in 1..=LONGEST {
        free = free * 2 - i32::from(counts[length]);
        if free < 0 {
            return Err(Damaged);
        }
        starts[length] = starts[length - 1] + usize::from(counts[length - 1]);
    }
    // Bits that stand for nothing are only fine where a single distance, or none, has a code.
    if free > 0 && counts.iter().sum::<u16>() > counts[1].min(1) {
        return Err(Damaged);
    }
    for (symbol, length) in lengths.iter().enumerate().filter(|(_, length)| **length > 0) {
        let place = &mut starts[usize::from(*length)];
        symbols[*place] = symbol as u16;
        *place += 1;
    }
    quick.fill(0);
    let (mut code, mut at) = (0_u16, 0);
    for length in 1..=quick.len().trailing_zeros() {
        code *= 2;
        for _ in 0..counts[length as usize] {
            // The first bit of a code is its highest one, and comes first.
            let first = usize::from(code.reverse_bits() >> (16 - length));
            for place in (first..quick.len()).step_by(1 << length) {
                quick[place] = symbols[at] << 4 | length as u16;
            }
            code += 1;
            at += 1;
        }
    }
    Ok(())
}

fn find(
    quick: &[u16],
    counts: &[u16; LONGEST + 1],
    symbols: &[u16],
    bits: u64,
    held: u32,
) -> Result<Option<(usize, u32)>, Damaged> {
    // The size of the table is a power of two.
    let quick = quick[bits as usize & (quick.len() - 1)];
    if quick > 0 {
        let length = u32::from(quick % 16);
        return Ok((length <= held).then_some((usize::from(quick / 16), length)));
    }
    let (mut code, mut first, mut at) = (0, 0, 0);
    for (length, count) in counts.iter().enumerate().skip(1) {
        if length as u32 > held {
            return Ok(None);
        }
        code |= (bits >> (length - 1)) as usize & 1;
        let count = usize::from(*count);
        if code < first + count {
            return Ok(Some((usize::from(symbols[at + code - first]), length as u32)));
        }
        at += count;
        (first, code) = ((first + count) * 2, code * 2);
    }
    Err(Damaged)
}

/// All of it is zeros before it is used, so that it takes no room in a program.
pub(crate) struct Inflate {
    letters: Codes<512, 288>,
    /// Also the codes that the lengths of the others are written in.
    distances: Codes<64, 32>,
    lengths: [u8; 320],
    state: State,
    is_last: bool,
    bits: u64,
    held: u32,
    /// How many bytes there are to copy from, up to all of the window.
    past: usize,
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum State {
    Block = 0,
    /// The length of bytes that are not packed.
    StoredLength,
    Stored(usize),
    Counts,
    /// The lengths of the codes for the lengths.
    Orders {
        letters: usize,
        distances: usize,
        orders: usize,
        at: usize,
    },
    Lengths {
        letters: usize,
        distances: usize,
        at: usize,
    },
    Symbols,
    Copy {
        length: usize,
        back: usize,
    },
    Over,
}

/// Where the shortest copy of each symbol starts, and how many bits say how much more it is.
const COPIES: [(u16, u8); 29] = steps(3, 4, 257);
const BACKS: [(u16, u8); 30] = steps(1, 2, 0);
/// The order in which the lengths of the codes for the lengths come.
const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Both tables of the format follow one rule: after the first ones, each group of symbols has one bit more.
const fn steps<const COUNT: usize>(first: u16, group: usize, symbol: usize) -> [(u16, u8); COUNT] {
    let (mut all, mut at, mut base) = ([(0, 0); COUNT], 0, first);
    while at < COUNT {
        let extra = if at < 2 * group { 0 } else { at / group - 1 };
        all[at] = (base, extra as u8);
        base = base.wrapping_add(1 << extra);
        at += 1;
    }
    // The longest copy has a symbol of its own, with no bits.
    if symbol == 257 {
        all[COUNT - 1] = (258, 0);
    }
    all
}

impl Inflate {
    pub const fn new() -> Self {
        Self {
            letters: Codes::EMPTY,
            distances: Codes::EMPTY,
            lengths: [0; 320],
            state: State::Block,
            is_last: false,
            bits: 0,
            held: 0,
            past: 0,
        }
    }

    pub fn restart(&mut self) {
        (self.state, self.is_last, self.bits, self.held, self.past) = (State::Block, false, 0, 0, 0);
    }

    pub const fn is_over(&self) -> bool {
        matches!(self.state, State::Over)
    }

    /// After the end, a byte that was taken and belongs to whatever follows. There are at most seven.
    pub fn left(&mut self) -> Option<u8> {
        self.take(self.held % 8);
        self.has(8).then(|| self.take(8) as u8)
    }

    /// Unpacks up to so many bytes to this place of the window, which is not beyond its end. When it gives none and is
    /// not over, it took everything.
    pub fn next(&mut self, input: &mut &[u8], window: &mut [u8], at: usize, room: usize) -> Result<usize, Damaged> {
        let mut count = 0;
        while count < room && !self.is_over() {
            if let State::Stored(left) = self.state {
                let taken = self.stored(input, &mut window[at + count..at + count + left.min(room - count)]);
                if taken == 0 && left > 0 {
                    break;
                }
                (count, self.past) = (count + taken, WINDOW.min(self.past + taken));
                self.state = if left > taken { State::Stored(left - taken) } else { self.after_block() };
                continue;
            }
            if let State::Copy { length, back } = self.state {
                let now = length.min(room - count);
                for here in at + count..at + count + now {
                    window[here] = window[(here + WINDOW - back) % WINDOW];
                }
                (count, self.past) = (count + now, WINDOW.min(self.past + now));
                self.state = if length > now { State::Copy { length: length - now, back } } else { State::Symbols };
                continue;
            }
            while self.held <= 56
                && let Some((byte, rest)) = input.split_first()
            {
                *input = rest;
                self.bits |= u64::from(*byte) << self.held;
                self.held += 8;
            }
            if let State::Symbols = self.state {
                match self.symbol()? {
                    None => break,
                    Some(Symbol::Letter(letter)) => {
                        window[at + count] = letter;
                        (count, self.past) = (count + 1, WINDOW.min(self.past + 1));
                    }
                    Some(Symbol::State(state)) => self.state = state,
                }
                continue;
            }
            match self.head()? {
                Some(state) => self.state = state,
                None => break,
            }
        }
        Ok(count)
    }

    const fn has(&self, count: u32) -> bool {
        self.held >= count
    }

    const fn take(&mut self, count: u32) -> usize {
        let bits = self.bits & ((1 << count) - 1);
        self.bits >>= count;
        self.held -= count;
        bits as usize
    }

    const fn after_block(&self) -> State {
        if self.is_last { State::Over } else { State::Block }
    }

    /// Bytes that are not packed. Those that were taken with the bits before them come first.
    fn stored(&mut self, input: &mut &[u8], out: &mut [u8]) -> usize {
        let mut count = 0;
        while count < out.len() && self.has(8) {
            out[count] = self.take(8) as u8;
            count += 1;
        }
        let (now, later) = input.split_at((out.len() - count).min(input.len()));
        out[count..count + now.len()].copy_from_slice(now);
        *input = later;
        count + now.len()
    }

    /// What comes next of all that is before the symbols of a block. None when there are not enough bits for it.
    fn head(&mut self) -> Result<Option<State>, Damaged> {
        Ok(Some(match self.state {
            State::Block if self.has(3) => {
                self.is_last = self.take(1) == 1;
                match self.take(2) {
                    0 => {
                        self.take(self.held % 8);
                        State::StoredLength
                    }
                    1 => {
                        // **Read** in RFC 1951, 3.2.6: the codes that need no table in the archive.
                        for (at, length) in self.lengths.iter_mut().enumerate() {
                            *length = match at {
                                0..144 | 280..288 => 8,
                                144..256 => 9,
                                256..280 => 7,
                                _ => 5,
                            };
                        }
                        self.letters.make(&self.lengths[..288])?;
                        self.distances.make(&self.lengths[288..])?;
                        State::Symbols
                    }
                    2 => State::Counts,
                    _ => return Err(Damaged),
                }
            }
            State::StoredLength if self.has(32) => {
                let (length, other) = (self.take(16), self.take(16));
                if length ^ other != 0xffff {
                    return Err(Damaged);
                }
                State::Stored(length)
            }
            State::Counts if self.has(14) => {
                let (letters, distances, orders) = (self.take(5) + 257, self.take(5) + 1, self.take(4) + 4);
                if letters > 286 || distances > 30 {
                    return Err(Damaged);
                }
                self.lengths[..ORDER.len()].fill(0);
                State::Orders { letters, distances, orders, at: 0 }
            }
            State::Orders { letters, distances, orders, at } if at == orders => {
                self.distances.make(&self.lengths[..ORDER.len()])?;
                State::Lengths { letters, distances, at: 0 }
            }
            State::Orders { letters, distances, orders, at } if self.has(3) => {
                self.lengths[usize::from(ORDER[at])] = self.take(3) as u8;
                State::Orders { letters, distances, orders, at: at + 1 }
            }
            State::Lengths { letters, distances, at } if at == letters + distances => {
                // Without a code for the end there is none.
                if self.lengths[256] == 0 {
                    return Err(Damaged);
                }
                self.letters.make(&self.lengths[..letters])?;
                self.distances.make(&self.lengths[letters..at])?;
                State::Symbols
            }
            State::Lengths { letters, distances, at } => {
                let Some((symbol, bits)) = self.distances.find(self.bits, self.held)? else { return Ok(None) };
                let (least, extra) = match symbol {
                    0..16 => (1, 0),
                    16 => (3, 2),
                    17 => (3, 3),
                    _ => (11, 7),
                };
                if !self.has(bits + extra) {
                    return Ok(None);
                }
                self.take(bits);
                let end = at + least + self.take(extra);
                let length = match symbol {
                    0..16 => symbol as u8,
                    16 => *at.checked_sub(1).and_then(|before| self.lengths.get(before)).ok_or(Damaged)?,
                    _ => 0,
                };
                if end > letters + distances {
                    return Err(Damaged);
                }
                self.lengths[at..end].fill(length);
                State::Lengths { letters, distances, at: end }
            }
            _ => return Ok(None),
        }))
    }

    /// The next letter, copy or end. None when there are not enough bits for all of it.
    fn symbol(&mut self) -> Result<Option<Symbol>, Damaged> {
        let Some((symbol, bits)) = self.letters.find(self.bits, self.held)? else { return Ok(None) };
        let copy = match symbol {
            0..256 => {
                self.take(bits);
                return Ok(Some(Symbol::Letter(symbol as u8)));
            }
            256 => {
                self.take(bits);
                return Ok(Some(Symbol::State(self.after_block())));
            }
            _ => symbol - 257,
        };
        let (length, extra) = COPIES.get(copy).copied().ok_or(Damaged)?;
        let first = bits + u32::from(extra);
        if !self.has(first) {
            return Ok(None);
        }
        let Some((symbol, code)) = self.distances.find(self.bits >> first, self.held - first)? else {
            return Ok(None);
        };
        let (back, more) = BACKS.get(symbol).copied().ok_or(Damaged)?;
        if !self.has(first + code + u32::from(more)) {
            return Ok(None);
        }
        self.take(bits);
        let length = usize::from(length) + self.take(extra.into());
        self.take(code);
        let back = usize::from(back) + self.take(more.into());
        if back > self.past {
            return Err(Damaged);
        }
        Ok(Some(Symbol::State(State::Copy { length, back })))
    }
}

enum Symbol {
    Letter(u8),
    State(State),
}
