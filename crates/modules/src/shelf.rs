// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// Who has which part of the memory that modules and their data share. It only knows addresses, and the memory itself is
/// of whoever has the shelf.
///
/// Things come and go in any order. Each gets the lowest place where it fits, and stays there, because there are
/// addresses of it.
#[derive(Debug)]
pub struct Shelf<const MOST: usize> {
    whole: Range<usize>,
    /// By their place, the lowest first.
    taken: [Range<usize>; MOST],
    count: usize,
    /// The least that was ever free.
    least: usize,
}

impl<const MOST: usize> Shelf<MOST> {
    pub const fn new(whole: Range<usize>) -> Self {
        let least = whole.end - whole.start;
        Self { whole, taken: [const { 0..0 }; MOST], count: 0, least }
    }

    /// None when no gap is wide enough, or when it already holds `MOST` things. `align` is a power of two.
    pub fn take(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        if self.count == MOST {
            return None;
        }
        let (at, range) = self.between().enumerate().find_map(|(at, Range { start, end })| {
            let start = start.checked_next_multiple_of(align)?;
            let range = start..start.checked_add(size)?;
            (range.end <= end).then_some((at, range))
        })?;
        self.taken[at..=self.count].rotate_right(1);
        self.taken[at] = range.clone();
        self.count += 1;
        self.least = self.least.min(self.free());
        Some(range)
    }

    /// Whoever had it has no address of it any more.
    pub fn give_back(&mut self, range: &Range<usize>) {
        if let Some(at) = self.taken().iter().position(|taken| taken == range) {
            self.taken[at..self.count].rotate_left(1);
            self.count -= 1;
        }
    }

    /// How much is free, all together.
    pub fn free(&self) -> usize {
        self.whole.len() - self.taken().iter().map(Range::len).sum::<usize>()
    }

    pub const fn least(&self) -> usize {
        self.least
    }

    pub fn whole(&self) -> Range<usize> {
        self.whole.clone()
    }

    /// What is free, by its place.
    pub fn gaps(&self) -> impl Iterator<Item = Range<usize>> {
        self.between().filter(|gap| !gap.is_empty())
    }

    /// Before, between and after what is taken, also where nothing is left.
    fn between(&self) -> impl Iterator<Item = Range<usize>> {
        let starts = core::iter::once(self.whole.start).chain(self.taken().iter().map(|range| range.end));
        let ends = self.taken().iter().map(|range| range.start).chain([self.whole.end]);
        starts.zip(ends).map(|(start, end)| start..end)
    }

    fn taken(&self) -> &[Range<usize>] {
        &self.taken[..self.count]
    }
}
