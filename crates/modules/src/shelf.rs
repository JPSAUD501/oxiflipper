// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// Who has which part of the memory that modules and their data share. It only knows addresses, and the memory itself is
/// of whoever has the shelf.
///
/// Things come and go in any order. Each gets the lowest or the highest place where it fits, and stays there, because
/// there are addresses of it.
#[derive(Debug)]
pub struct Shelf<const MOST: usize> {
    whole: Range<usize>,
    /// By their place, the lowest first.
    taken: [Range<usize>; MOST],
    count: usize,
}

impl<const MOST: usize> Shelf<MOST> {
    pub const fn new(whole: Range<usize>) -> Self {
        Self { whole, taken: [const { 0..0 }; MOST], count: 0 }
    }

    /// None when no gap is wide enough, or when it already holds `MOST` things. `align` is a power of two.
    pub fn take(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        if self.count == MOST {
            return None;
        }
        let starts = core::iter::once(self.whole.start).chain(self.taken().iter().map(|range| range.end));
        let ends = self.taken().iter().map(|range| range.start).chain([self.whole.end]);
        let (at, range) = starts.zip(ends).enumerate().find_map(|(at, (start, end))| {
            let start = start.checked_next_multiple_of(align)?;
            let range = start..start.checked_add(size)?;
            (range.end <= end).then_some((at, range))
        })?;
        Some(self.put(at, range))
    }

    fn put(&mut self, at: usize, range: Range<usize>) -> Range<usize> {
        self.taken[at..=self.count].rotate_right(1);
        self.taken[at] = range.clone();
        self.count += 1;
        range
    }

    /// The same, in the highest place where it fits. What is small and stays for long goes there, so that what is large and
    /// comes and goes finds one gap.
    pub fn take_last(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        if self.count == MOST {
            return None;
        }
        let starts = core::iter::once(self.whole.start).chain(self.taken().iter().map(|range| range.end));
        let ends = self.taken().iter().map(|range| range.start).chain([self.whole.end]);
        let gaps = starts.zip(ends).enumerate();
        let fitting = gaps.filter_map(|(at, (start, end))| {
            let first = end.checked_sub(size)? & !(align - 1);
            (first >= start).then_some((at, first..first + size))
        });
        let (at, range) = fitting.last()?;
        Some(self.put(at, range))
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

    fn taken(&self) -> &[Range<usize>] {
        &self.taken[..self.count]
    }
}
