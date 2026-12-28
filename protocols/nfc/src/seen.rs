// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write};
use core::ops::Range;

use oxiflipper_files::Items;
use oxiflipper_stays::Stays;

/// Which parts of a card were read: its pages, blocks or sectors. It has room for 32 of them in each word.
///
/// A read that was cut short, or a card that keeps something to itself, leaves holes. They are part of the result, and
/// whoever shows it can say what was read and what is missing.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Seen<const WORDS: usize> {
    words: [u32; WORDS],
    total: u16,
}

impl<const WORDS: usize> Seen<WORDS> {
    /// Of a card with this many parts. Those that there is no room for are not counted.
    pub const fn new(total: u16) -> Self {
        let room = WORDS * 32;
        Self { words: [0; WORDS], total: if total as usize > room { room as u16 } else { total } }
    }

    pub fn mark(&mut self, at: u16) {
        if at < self.total {
            self.words[usize::from(at / 32)] |= 1 << (at % 32);
        }
    }

    #[inline]
    pub fn has(&self, at: u16) -> bool {
        at < self.total && self.words[usize::from(at / 32)] >> (at % 32) & 1 != 0
    }

    pub fn total(&self) -> u16 {
        self.total
    }

    pub fn count(&self) -> u16 {
        self.words.iter().map(|word| word.count_ones() as u16).sum()
    }

    pub fn is_whole(&self) -> bool {
        self.count() == self.total
    }

    /// The holes, from the first part to the last.
    pub fn missing(&self) -> impl Iterator<Item = Range<u16>> {
        let mut at = 0;
        core::iter::from_fn(move || {
            let start = (at..self.total).find(|at| !self.has(*at))?;
            at = (start..self.total).find(|at| self.has(*at)).unwrap_or(self.total);
            Some(start..at)
        })
    }
}

/// The numbers of the parts that are missing, for a line of a file.
impl<const WORDS: usize> Items for Seen<WORDS> {
    fn count(&self) -> usize {
        self.missing().map(|hole| hole.len()).sum()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        self.missing().flatten().nth(at).map_or(Ok(()), |part| write!(out, "{part}"))
    }
}
