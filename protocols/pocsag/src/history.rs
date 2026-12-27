// SPDX-License-Identifier: GPL-3.0-only

use crate::word::Content;
use crate::{Call, Page};

/// What became of a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Added {
    /// It is the last one in the list.
    New,
    /// The last one was sent once more.
    Held,
    Full,
}

/// The pages that were heard, the oldest first. `T` is what else is worth to know of each, such as the frequency.
///
/// A page takes no more room than its words, and here is enough for 50 texts of 114 letters. When there is no place or
/// no room, nothing more is added, so that nothing is lost that a person waited for.
#[derive(Clone, Debug)]
pub struct History<T, const PAGES: usize = 50, const WORDS: usize = 2000> {
    /// The first `count` of them are there.
    pages: [Option<Kept<T>>; PAGES],
    count: usize,
    contents: [Content; WORDS],
    /// When something was added or heard again.
    last: u32,
}

#[derive(Clone, Copy, Debug)]
struct Kept<T> {
    call: Call,
    with: T,
    /// Where its words end, and those of the next page start.
    end: usize,
}

impl<T: Copy, const PAGES: usize, const WORDS: usize> Default for History<T, PAGES, WORDS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy, const PAGES: usize, const WORDS: usize> History<T, PAGES, WORDS> {
    /// In milliseconds. What comes again in less is one page that was sent twice.
    const AGAIN: u32 = 500;

    pub const fn new() -> Self {
        Self { pages: [None; PAGES], count: 0, contents: [Content::new(0, false); WORDS], last: 0 }
    }

    /// `now` is in milliseconds, from any start, and may start again at zero.
    pub fn add(&mut self, page: Page<'_>, with: T, now: u32) -> Added {
        let is_again = self.pages().next_back().is_some_and(|(last, _)| last.is_same(&page));
        if is_again && now.wrapping_sub(self.last) < Self::AGAIN {
            self.last = now;
            return Added::Held;
        }
        let from = self.start_of(self.count);
        let end = from + page.contents.len();
        let (Some(place), Some(room)) = (self.pages.get_mut(self.count), self.contents.get_mut(from..end)) else {
            return Added::Full;
        };
        room.copy_from_slice(page.contents);
        *place = Some(Kept { call: page.call, with, end });
        self.count += 1;
        self.last = now;
        Added::New
    }

    pub fn pages(&self) -> impl DoubleEndedIterator<Item = (Page<'_>, &T)> {
        (0..self.count).filter_map(|at| self.get(at))
    }

    pub fn get(&self, at: usize) -> Option<(Page<'_>, &T)> {
        let Kept { call, with, end } = self.pages.get(at)?.as_ref()?;
        Some((Page { call: *call, contents: &self.contents[self.start_of(at)..*end] }, with))
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    fn start_of(&self, at: usize) -> usize {
        self.pages[..at].last().and_then(Option::as_ref).map_or(0, |before| before.end)
    }
}
