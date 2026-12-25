// SPDX-License-Identifier: GPL-3.0-only

use crate::Code;

/// The codes that were heard, the oldest first. `T` is what else is worth to know of each, such as the frequency.
#[derive(Clone, Debug)]
pub struct History<T, const MOST: usize> {
    /// The first `count` of them are there.
    items: [Option<Heard<T>>; MOST],
    count: usize,
    /// When something was added or heard again.
    last: u32,
    when_full: WhenFull,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard<T> {
    pub code: Code,
    pub with: T,
    /// How often the same code was in the list already when this one came.
    pub times_before: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WhenFull {
    /// Nothing more is added, so that nothing is lost that a person waited for.
    Stop,
    ForgetOldest,
}

/// What became of a code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Added {
    /// It is the last one in the list.
    New,
    /// The button of the last one is still held.
    Held,
    Full,
}

impl<T: Copy, const MOST: usize> History<T, MOST> {
    /// In milliseconds. A remote that is held says the same again in less.
    const HELD: u32 = 600;

    pub const fn new(when_full: WhenFull) -> Self {
        Self { items: [None; MOST], count: 0, last: 0, when_full }
    }

    /// `now` is in milliseconds, from any start, and may start again at zero.
    pub fn add(&mut self, code: Code, with: T, now: u32) -> Added {
        let is_held = self.items().next_back().is_some_and(|last| last.code.is_same(&code));
        if is_held && now.wrapping_sub(self.last) < Self::HELD {
            self.last = now;
            return Added::Held;
        }
        let before = self.items().rev().find(|item| item.code.is_same(&code));
        let times_before = before.map_or(0, |item| item.times_before.saturating_add(1));
        if self.count == MOST {
            if self.when_full == WhenFull::Stop || MOST == 0 {
                return Added::Full;
            }
            self.remove(0);
        }
        self.items[self.count] = Some(Heard { code, with, times_before });
        self.count += 1;
        self.last = now;
        Added::New
    }

    pub fn items(&self) -> impl DoubleEndedIterator<Item = &Heard<T>> {
        self.items[..self.count].iter().flatten()
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn get(&self, at: usize) -> Option<&Heard<T>> {
        self.items.get(at)?.as_ref()
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.count {
            self.items[at..self.count].rotate_left(1);
            self.count -= 1;
            self.items[self.count] = None;
        }
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.when_full);
    }

    /// Keeps only the last one of each code.
    pub fn remove_repeats(&mut self) {
        let mut at = 0;
        while let Some(item) = self.get(at) {
            let is_later = |later: &Heard<T>| later.code.is_same(&item.code);
            if self.items().skip(at + 1).any(is_later) { self.remove(at) } else { at += 1 }
        }
    }
}
