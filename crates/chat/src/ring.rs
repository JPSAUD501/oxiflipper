// SPDX-License-Identifier: GPL-3.0-only

/// Bytes that wait, the oldest first.
pub struct Ring<const ROOM: usize> {
    bytes: [u8; ROOM],
    start: usize,
    length: usize,
}

impl<const ROOM: usize> Ring<ROOM> {
    pub const fn new() -> Self {
        Self { bytes: [0; ROOM], start: 0, length: 0 }
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Takes all of it, or nothing when there is no room for all.
    pub fn push(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() > ROOM - self.length {
            return false;
        }
        for byte in bytes {
            self.bytes[(self.start + self.length) % ROOM] = *byte;
            self.length += 1;
        }
        true
    }

    /// Gives as many as there is room for, and keeps them.
    pub fn copy(&self, into: &mut [u8]) -> usize {
        let count = self.length.min(into.len());
        for (at, byte) in into[..count].iter_mut().enumerate() {
            *byte = self.bytes[(self.start + at) % ROOM];
        }
        count
    }

    /// Forgets as many. They have to be there.
    pub fn skip(&mut self, count: usize) {
        self.start = (self.start + count) % ROOM;
        self.length -= count;
    }

    pub fn clear(&mut self) {
        self.length = 0;
    }
}
