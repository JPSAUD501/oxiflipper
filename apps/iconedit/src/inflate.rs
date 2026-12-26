// SPDX-License-Identifier: GPL-3.0-only

//! Unpacks what is in a PNG: zlib, RFC 1950 and 1951. The window is lent by whoever calls, and may be smaller than the
//! 32 KB that a file can point back.

use crate::write::{Adler, Sum};

/// Why it ended before its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// Nothing more comes in.
    Cut,
    Wrong,
    /// It points further back than the window goes.
    NoRoom,
    /// Whoever takes the bytes has enough.
    Enough,
}

/// The most codes that an alphabet has.
const CODES: usize = 288;
/// For the lengths 3 to 257, from the code 257 on: the first one, and how many bits come after it.
const LENGTHS: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
/// The order in which the lengths of the codes for the lengths come.
const ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

struct Inflater<'a> {
    input: &'a mut dyn Iterator<Item = u8>,
    /// The lowest one comes first.
    bits: u32,
    count: u32,
    window: &'a mut [u8],
    /// How many bytes there were.
    at: usize,
    sum: Adler,
    each: &'a mut dyn FnMut(u8) -> bool,
}

/// Gives each byte to `each`, until that says that it has enough.
pub fn inflate(
    input: &mut dyn Iterator<Item = u8>,
    window: &mut [u8],
    each: &mut dyn FnMut(u8) -> bool,
) -> Result<(), Stop> {
    let (Some(method), Some(flags)) = (input.next(), input.next()) else { return Err(Stop::Cut) };
    let has_dictionary = flags & 0x20 != 0;
    if method & 15 != 8 || has_dictionary || !u16::from_be_bytes([method, flags]).is_multiple_of(31) {
        return Err(Stop::Wrong);
    }
    let mut inflater = Inflater { input, bits: 0, count: 0, window, at: 0, sum: Adler::default(), each };
    while !inflater.block()? {}
    (inflater.bits, inflater.count) = (0, 0);
    let mut sum = 0;
    for _ in 0..4 {
        sum = sum << 8 | inflater.take(8)?;
    }
    if sum == inflater.sum.end() { Ok(()) } else { Err(Stop::Wrong) }
}

impl Inflater<'_> {
    fn take(&mut self, count: u32) -> Result<u32, Stop> {
        while self.count < count {
            self.bits |= u32::from(self.input.next().ok_or(Stop::Cut)?) << self.count;
            self.count += 8;
        }
        let bits = self.bits & ((1 << count) - 1);
        self.bits >>= count;
        self.count -= count;
        Ok(bits)
    }

    fn give(&mut self, byte: u8) -> Result<(), Stop> {
        let length = self.window.len();
        if let Some(place) = self.at.checked_rem(length) {
            self.window[place] = byte;
        }
        self.at += 1;
        self.sum.add(byte);
        if (self.each)(byte) { Ok(()) } else { Err(Stop::Enough) }
    }

    /// Whether it was the last one.
    fn block(&mut self) -> Result<bool, Stop> {
        let is_last = self.take(1)? == 1;
        match self.take(2)? {
            0 => self.stored()?,
            1 => {
                let mut lengths = [8; CODES];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                self.codes(&Codes::new(&lengths)?, &Codes::new(&[5; 30])?)?;
            }
            2 => self.own_codes()?,
            _ => return Err(Stop::Wrong),
        }
        Ok(is_last)
    }

    fn stored(&mut self) -> Result<(), Stop> {
        // It starts with a whole byte.
        (self.bits, self.count) = (0, 0);
        let (length, check) = (self.take(16)?, self.take(16)?);
        if length != check ^ 0xffff {
            return Err(Stop::Wrong);
        }
        for _ in 0..length {
            let byte = self.take(8)? as u8;
            self.give(byte)?;
        }
        Ok(())
    }

    fn own_codes(&mut self) -> Result<(), Stop> {
        let lengths = self.take(5)? as usize + 257;
        let distances = self.take(5)? as usize + 1;
        let orders = self.take(4)? as usize + 4;
        if lengths > 286 || distances > 30 {
            return Err(Stop::Wrong);
        }
        let mut all = [0; 286 + 30];
        for place in &ORDER[..orders] {
            all[usize::from(*place)] = self.take(3)? as u8;
        }
        let codes = Codes::new(&all[..ORDER.len()])?;
        all.fill(0);
        let mut at = 0;
        while at < lengths + distances {
            let (length, times) = match codes.next(self)? {
                length @ 0..=15 => (length as u8, 1),
                16 => (*at.checked_sub(1).and_then(|at| all.get(at)).ok_or(Stop::Wrong)?, self.take(2)? + 3),
                17 => (0, self.take(3)? + 3),
                _ => (0, self.take(7)? + 11),
            };
            let end = at + times as usize;
            all[..lengths + distances].get_mut(at..end).ok_or(Stop::Wrong)?.fill(length);
            at = end;
        }
        self.codes(&Codes::new(&all[..lengths])?, &Codes::new(&all[lengths..lengths + distances])?)
    }

    fn codes(&mut self, lengths: &Codes, distances: &Codes) -> Result<(), Stop> {
        loop {
            match lengths.next(self)? {
                byte @ 0..=255 => self.give(byte as u8)?,
                256 => return Ok(()),
                code => {
                    let (first, extra) = *LENGTHS.get(usize::from(code) - 257).ok_or(Stop::Wrong)?;
                    let length = u32::from(first) + self.take(extra.into())?;
                    let code = u32::from(distances.next(self)?);
                    // Two codes for each number of bits, after the first four.
                    let extra = (code / 2).saturating_sub(1);
                    let first = if code < 4 { code } else { (2 + code % 2) << extra };
                    let back = (first + self.take(extra)? + 1) as usize;
                    self.copy(back, length)?;
                }
            }
        }
    }

    fn copy(&mut self, back: usize, length: u32) -> Result<(), Stop> {
        if back > self.at {
            return Err(Stop::Wrong);
        }
        if back > self.window.len() {
            return Err(Stop::NoRoom);
        }
        for _ in 0..length {
            let byte = self.window[(self.at - back) % self.window.len()];
            self.give(byte)?;
        }
        Ok(())
    }
}

/// The codes of an alphabet, by how long each is.
struct Codes {
    /// How many there are of each length.
    counts: [u16; 16],
    /// From the shortest on, and those of one length in order.
    letters: [u16; CODES],
}

impl Codes {
    fn new(lengths: &[u8]) -> Result<Self, Stop> {
        let mut codes = Self { counts: [0; 16], letters: [0; CODES] };
        lengths.iter().for_each(|length| codes.counts[usize::from(*length)] += 1);
        codes.counts[0] = 0;
        let mut left = 1_i32;
        for count in &codes.counts[1..] {
            left = left * 2 - i32::from(*count);
            if left < 0 {
                return Err(Stop::Wrong);
            }
        }
        let mut places = [0; 16];
        for length in 1..16 {
            places[length] = places[length - 1] + usize::from(codes.counts[length - 1]);
        }
        for (letter, length) in (0..).zip(lengths).filter(|(_, length)| **length > 0) {
            let place = &mut places[usize::from(*length)];
            codes.letters[*place] = letter;
            *place += 1;
        }
        Ok(codes)
    }

    fn next(&self, inflater: &mut Inflater<'_>) -> Result<u16, Stop> {
        let (mut code, mut first, mut place) = (0, 0, 0);
        for count in &self.counts[1..] {
            let count = u32::from(*count);
            code |= inflater.take(1)?;
            if code < first + count {
                return Ok(self.letters[(place + code - first) as usize]);
            }
            place += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Stop::Wrong)
    }
}
