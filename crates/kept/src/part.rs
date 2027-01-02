// SPDX-License-Identifier: GPL-3.0-only

//! The one form that everything has in the pages. A value is one part, or several where a page ended in the middle of it. A
//! part is a piece with the sum of all the rest and its [`Head`], and then the bytes, with zeros up to the end of the last
//! piece. The first byte of a value is its version.

use oxiflipper_rescue::{Crc, Piece};

use crate::pages::{PIECE, Pages, piece};

/// What a part says of itself, in 32 bits from the lowest on: how many of the bytes it has (12), from which one on (9, in
/// pieces), the turn of the value (3), whether the value ends here, its number (5), and two bits that are set. No text has a
/// byte like that last one before a version, so none can look like the start of a value, wherever a cut left it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Head(u32);

const MARK: u32 = 3 << 30;
const FROM: u32 = 12;
const TURN: u32 = 21;
const LAST: u32 = 1 << 24;
const NUMBER: u32 = 25;
/// The next one is what blank flash has.
pub const MOST: usize = 30;
/// What fits in the numbers of a head.
pub const LONGEST: usize = (1 << (TURN - FROM)) * PIECE - PIECE;

impl Head {
    /// Of a whole value. Without a byte, not even for its version, it takes the value away.
    pub const fn new(number: u8, turn: u8, length: usize) -> Self {
        Self(MARK | (number as u32) << NUMBER | LAST | (turn as u32 & 7) << TURN | length as u32)
    }

    /// As many of its bytes as this, for a first part, and then what is left.
    pub const fn split(self, count: usize) -> (Self, Self) {
        let left = self.0 - count as u32 + (((count / PIECE) as u32) << FROM);
        (Self(self.0 & !LAST & !0xfff | count as u32), Self(left))
    }

    const fn is_one(self) -> bool {
        self.0 >= MARK && self.number() as usize <= MOST
    }

    pub const fn number(self) -> u8 {
        (self.0 >> NUMBER & 31) as u8
    }

    /// The parts of one value have the same, and the value after it has the next.
    pub const fn turn(self) -> u8 {
        (self.0 >> TURN & 7) as u8
    }

    /// It is the part that ends at this byte of the value that has this last one.
    pub fn is_of(self, last: Self, end: usize) -> bool {
        let is_right = if end == last.end() { self == last } else { !self.is_last() && self.count() > 0 };
        is_right && (self.number(), self.turn(), self.end()) == (last.number(), last.turn(), end)
    }

    /// It is a whole value of this number, in one part.
    pub const fn is_all_of(self, number: u8) -> bool {
        self.number() == number && self.is_last() && self.from() == 0
    }

    pub const fn is_last(self) -> bool {
        self.0 & LAST != 0
    }

    pub const fn from(self) -> usize {
        (self.0 >> FROM & 0x1ff) as usize * PIECE
    }

    pub const fn count(self) -> usize {
        (self.0 & 0xfff) as usize
    }

    /// Of the last one this is how long the value is.
    pub const fn end(self) -> usize {
        self.from() + self.count()
    }

    pub const fn bytes(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }
}

/// What so many bytes take in one part.
pub const fn size(count: usize) -> usize {
    PIECE + count.next_multiple_of(PIECE)
}

/// One that is there.
#[derive(Clone, Copy)]
pub struct Part {
    pub head: Head,
    /// Where its first piece is, counted from the start of the first page.
    pub at: usize,
    /// The sum is right. Of any other one only the first piece can be trusted, when it has what nobody else would have there.
    pub is_whole: bool,
}

impl Part {
    /// What starts here and ends before `end`.
    pub fn read(pages: &impl Pages, at: usize, end: usize) -> Option<Self> {
        let [a, b, c, d, rest @ ..] = piece(pages, at)?;
        let head = Head(u32::from_le_bytes(rest));
        let end = Some(at + size(head.count())).filter(|its| head.is_one() && *its <= end)?;
        let mut sum = Crc::new();
        sum.add(&rest);
        let (mut from, mut bytes) = (at + PIECE, [0; 64]);
        let mut is_whole = true;
        while from < end {
            let bytes = &mut bytes[..(end - from).min(64)];
            is_whole &= pages.read(from, bytes).is_ok();
            sum.add(bytes);
            from += bytes.len();
        }
        Some(Self { head, at, is_whole: is_whole && sum.sum() == u32::from_le_bytes([a, b, c, d]) })
    }

    /// Its bytes from this one of the value on, which it has.
    pub fn read_at(&self, pages: &impl Pages, from: usize, into: &mut [u8]) -> bool {
        pages.read(self.at + PIECE + from - self.head.from(), into).is_ok()
    }
}

/// The first piece, for what all the others had.
pub fn first(sum: &Crc, head: Head) -> Piece {
    let ([a, b, c, d], [e, f, g, h]) = (sum.sum().to_le_bytes(), head.bytes());
    [a, b, c, d, e, f, g, h]
}
