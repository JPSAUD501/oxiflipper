// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// Who has which part of the memory that modules and their data share. It only knows addresses, and the memory itself is
/// of whoever has the shelf.
///
/// Things come and go in any order, and each stays where it is, because there are addresses of it. So how long it stays says
/// where it goes, or one in the middle makes two rooms of one:
///
/// - What is open gets the lowest place where it fits.
/// - What works beside it, and goes before it, gets the highest.
/// - What stays while all of that comes and goes gets a place in the first `APART` bytes, where nothing else is.
/// - What stays and can [rise](Shelf::raise) gets the highest place too, and a higher one as soon as there is one.
#[derive(Debug)]
pub struct Shelf<const MOST: usize, const APART: usize> {
    whole: Range<usize>,
    /// By their place, the lowest first.
    taken: [Range<usize>; MOST],
    count: usize,
    /// The least that was ever free.
    least: usize,
}

impl<const MOST: usize, const APART: usize> Shelf<MOST, APART> {
    pub const fn new(whole: Range<usize>) -> Self {
        let least = (whole.end - whole.start).saturating_sub(APART);
        Self { whole, taken: [const { 0..0 }; MOST], count: 0, least }
    }

    /// None when no gap is wide enough, or when it already holds `MOST` things. `align` is a power of two.
    pub fn take(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        self.take_lowest(self.shared(), size, align)
    }

    /// The same for what stays for long and cannot move. What takes more than half of that room is at its start and the
    /// others at its end, so that none of them is ever where the large one goes.
    pub fn take_apart(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        let of = self.whole.start..self.shared().start;
        if size > APART / 2 { self.take_lowest(of, size, align) } else { self.take_highest(of, size, align) }
    }

    fn take_lowest(&mut self, of: Range<usize>, size: usize, align: usize) -> Option<Range<usize>> {
        let found = (0..=self.count).find_map(|at| {
            let gap = self.gap(at, &of);
            let start = gap.start.checked_next_multiple_of(align)?;
            let range = start..start.checked_add(size)?;
            (range.end <= gap.end).then_some((at, range))
        });
        self.put(found?)
    }

    /// As [`take`](Shelf::take) from the other end.
    pub fn take_last(&mut self, size: usize, align: usize) -> Option<Range<usize>> {
        self.take_highest(self.shared(), size, align)
    }

    fn take_highest(&mut self, of: Range<usize>, size: usize, align: usize) -> Option<Range<usize>> {
        let found = (0..=self.count).rev().find_map(|at| {
            let gap = self.gap(at, &of);
            let start = gap.end.checked_sub(size)? / align * align;
            (start >= gap.start).then_some((at, start..start + size))
        });
        self.put(found?)
    }

    /// The highest place where this thing could be now. What is there has to go there too, and the two may overlap. What is
    /// apart stays.
    pub fn raise(&mut self, range: &Range<usize>, align: usize) -> Range<usize> {
        if range.start < self.shared().start {
            return range.clone();
        }
        self.give_back(range);
        self.take_last(range.len(), align).unwrap_or_else(|| range.clone())
    }

    /// All but what is apart.
    fn shared(&self) -> Range<usize> {
        (self.whole.start + APART).min(self.whole.end)..self.whole.end
    }

    /// What is free there before the thing with this number, or after the last one. It ends before it starts when that is
    /// somewhere else, so that not even nothing fits.
    fn gap(&self, at: usize, of: &Range<usize>) -> Range<usize> {
        let start = at.checked_sub(1).map_or(of.start, |before| self.taken[before].end);
        start.max(of.start)..self.taken().get(at).map_or(of.end, |after| after.start).min(of.end)
    }

    fn put(&mut self, (at, range): (usize, Range<usize>)) -> Option<Range<usize>> {
        self.taken.get_mut(at..=self.count)?.rotate_right(1);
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

    /// Leaves whoever has this range only its first `size` bytes, and gives back the rest. None when it has fewer.
    pub fn shrink(&mut self, range: &Range<usize>, size: usize) -> Option<Range<usize>> {
        let taken = self.taken[..self.count].iter_mut().find(|taken| *taken == range)?;
        if size > taken.len() {
            return None;
        }
        taken.end = taken.start + size;
        Some(taken.clone())
    }

    /// The most that one thing can still get.
    pub fn widest(&self, align: usize) -> usize {
        let width = |gap: Range<usize>| Some(gap.end.saturating_sub(gap.start.checked_next_multiple_of(align)?));
        self.gaps().filter_map(width).max().unwrap_or(0)
    }

    /// How much is free, all together. What is apart never counts.
    pub fn free(&self) -> usize {
        self.gaps().map(|gap| gap.len()).sum()
    }

    /// The least that was ever free.
    pub const fn least(&self) -> usize {
        self.least
    }

    pub fn whole(&self) -> Range<usize> {
        self.whole.clone()
    }

    /// Where there is something free, the lowest first.
    pub fn gaps(&self) -> impl Iterator<Item = Range<usize>> {
        (0..=self.count).map(|at| self.gap(at, &self.shared())).filter(|gap| !gap.is_empty())
    }

    pub fn taken(&self) -> &[Range<usize>] {
        &self.taken[..self.count]
    }
}
