// SPDX-License-Identifier: GPL-3.0-only

use crate::record;

/// In bytes.
pub const LONGEST_NAME: usize = 24;

/// The name of a value, and the most bytes that the value can have. A limit for each keeps one from taking the room of
/// the others.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key<'a> {
    name: &'a str,
    limit: usize,
    is_twice: bool,
}

impl<'a> Key<'a> {
    /// `None` when the name is empty or longer than [`LONGEST_NAME`], or when no value can be as long as this.
    pub const fn new(name: &'a str, limit: usize) -> Option<Self> {
        let is_name = !name.is_empty() && name.len() <= LONGEST_NAME;
        if is_name && limit <= record::LONGEST_VALUE { Some(Self { name, limit, is_twice: false }) } else { None }
    }

    /// Its value is written twice, one behind the other. So a single place that is damaged later never brings the one from
    /// before back, for whoever would rather have none.
    pub const fn twice(self) -> Self {
        Self { is_twice: true, ..self }
    }

    pub(crate) const fn copies(&self) -> usize {
        if self.is_twice { 2 } else { 1 }
    }

    /// What all of these can take together, to compare it with [`Store::room`](crate::Store::room).
    pub const fn rooms(keys: &[Self]) -> usize {
        let (mut rooms, mut at) = (0, 0);
        while at < keys.len() {
            rooms += keys[at].room();
            at += 1;
        }
        rooms
    }

    /// The same name, for a value that has this many bytes and no more.
    pub(crate) const fn up_to(self, limit: usize) -> Self {
        Self { limit, ..self }
    }

    pub const fn name(&self) -> &'a str {
        self.name
    }

    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// The most that this can take of [`Store::room`](crate::Store::room).
    pub const fn room(&self) -> usize {
        record::size(self.name.len(), self.limit) * self.copies()
    }
}
