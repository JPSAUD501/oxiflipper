// SPDX-License-Identifier: GPL-3.0-only

/// What waits between two sides, the oldest first.
pub struct Ring<T, const SIZE: usize> {
    all: [T; SIZE],
    first: usize,
    length: usize,
}

impl<T: Copy, const SIZE: usize> Ring<T, SIZE> {
    pub const fn new(filler: T) -> Self {
        Self { all: [filler; SIZE], first: 0, length: 0 }
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub const fn room(&self) -> usize {
        SIZE - self.length
    }

    /// Takes as many as there is room for, and says how many.
    pub fn put(&mut self, more: &[T]) -> usize {
        let count = more.len().min(self.room());
        for (at, one) in more[..count].iter().enumerate() {
            self.all[(self.first + self.length + at) % SIZE] = *one;
        }
        self.length += count;
        count
    }

    pub fn take(&mut self, into: &mut [T]) -> usize {
        let count = into.len().min(self.length);
        for (at, place) in into[..count].iter_mut().enumerate() {
            *place = self.all[(self.first + at) % SIZE];
        }
        self.first = (self.first + count) % SIZE;
        self.length -= count;
        count
    }

    pub const fn clear(&mut self) {
        (self.first, self.length) = (0, 0);
    }
}
