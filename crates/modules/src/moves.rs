// SPDX-License-Identifier: GPL-3.0-only

//! An image is linked as if it started at 0. Where it has an address of itself, that address has to move with it. These
//! places are in the file as a stream of 16-bit words, two bytes for most of them.
//!
//! A word has the kind in its two highest bits. The rest is how many halfwords further on the place is than the one
//! before it.
//!
//! What a module calls in the firmware has a place too. The image has only a number there, and whoever puts the module in
//! memory knows the address.

/// An address of the module itself, in one of the three ways that code of this chip has them, or one that is not in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moves {
    /// The four bytes of one, among data.
    Whole,
    /// The lower half, in a `MOVW`.
    Low,
    /// The upper half, in a `MOVT`. The lower half of the same address says whether the sum carries, and it is not in the
    /// instruction.
    High { low: u16 },
    /// The four bytes with the number of a function that the firmware lends.
    Lent,
}

/// With the longest step there is only the way to the next place, and with any other a [`Moves::Lent`].
const LENT: u16 = 0;
const WHOLE: u16 = 1;
const LOW: u16 = 2;
const HIGH: u16 = 3;
const LONGEST_STEP: u16 = (1 << 14) - 1;

/// The stream has something that the tool would not write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAMove;

impl Moves {
    /// Writes one that is `by` bytes after the one before it.
    pub fn write(self, by: u32, mut out: impl FnMut(u16)) {
        let mut halfwords = by / 2;
        while halfwords >= LONGEST_STEP.into() {
            out(LENT << 14 | LONGEST_STEP);
            halfwords -= u32::from(LONGEST_STEP);
        }
        let kind = match self {
            Self::Whole => WHOLE,
            Self::Low => LOW,
            Self::High { .. } => HIGH,
            Self::Lent => LENT,
        };
        out(kind << 14 | halfwords as u16);
        if let Self::High { low } = self {
            out(low);
        }
    }
}

/// Reads the stream, a word at a time, and corrects the image for where it is.
#[derive(Clone, Debug)]
pub struct Mover<'l> {
    base: u32,
    /// The address of each function that is lent, by its number.
    lent: &'l [u32],
    at: usize,
    /// The next word is the lower half of the address whose upper half is at this place.
    waits: bool,
}

impl<'l> Mover<'l> {
    /// `base` is the address of the first byte of the image.
    pub const fn new(base: u32, lent: &'l [u32]) -> Self {
        Self { base, lent, at: 0, waits: false }
    }

    pub fn feed(&mut self, word: u16, image: &mut [u8]) -> Result<(), NotAMove> {
        if self.waits {
            self.waits = false;
            let carry = u32::from(word) + (self.base & 0xFFFF) > 0xFFFF;
            return self.change_half(image, (self.base >> 16) as u16 + u16::from(carry));
        }
        self.at += usize::from(word & LONGEST_STEP) * 2;
        match word >> 14 {
            LENT if word == LONGEST_STEP => {}
            LENT => {
                let bytes = self.place(image)?;
                *bytes = self.lent.get(u32::from_le_bytes(*bytes) as usize).ok_or(NotAMove)?.to_le_bytes();
            }
            WHOLE => {
                let bytes = self.place(image)?;
                *bytes = u32::from_le_bytes(*bytes).wrapping_add(self.base).to_le_bytes();
            }
            LOW => self.change_half(image, self.base as u16)?,
            _ => self.waits = true,
        }
        Ok(())
    }

    /// Whether the stream may end here.
    pub const fn is_done(&self) -> bool {
        !self.waits
    }

    /// Adds to the 16 bits that a `MOVW` or a `MOVT` puts in a register. The instruction has them in four pieces
    /// (**Read** in the ARMv7-M Architecture Reference Manual, A7.7.76 and A7.7.79).
    fn change_half(&self, image: &mut [u8], by: u16) -> Result<(), NotAMove> {
        let bytes = self.place(image)?;
        let [a, b, c, d] = *bytes;
        let (first, second) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
        let half = (first & 0xF) << 12 | (first >> 10 & 1) << 11 | (second >> 12 & 7) << 8 | second & 0xFF;
        let half = half.wrapping_add(by);
        let first = first & !0x040F | half >> 12 | (half >> 11 & 1) << 10;
        let second = second & !0x70FF | (half >> 8 & 7) << 12 | half & 0xFF;
        let ([a, b], [c, d]) = (first.to_le_bytes(), second.to_le_bytes());
        *bytes = [a, b, c, d];
        Ok(())
    }

    fn place<'i>(&self, image: &'i mut [u8]) -> Result<&'i mut [u8; 4], NotAMove> {
        image.get_mut(self.at..).and_then(<[u8]>::first_chunk_mut).ok_or(NotAMove)
    }
}
