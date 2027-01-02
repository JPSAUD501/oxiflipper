// SPDX-License-Identifier: GPL-3.0-only

/// Two packets of the cable.
const ROOM: usize = 128;

/// What was typed and nobody read yet.
pub struct Heard {
    bytes: [u8; ROOM],
    length: usize,
}

impl Default for Heard {
    fn default() -> Self {
        Self::new()
    }
}

impl Heard {
    pub const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0 }
    }

    pub(crate) fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn left(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// Drops the first ones, which somebody has.
    pub fn skip(&mut self, count: usize) {
        self.bytes.copy_within(count..self.length, 0);
        self.length -= count;
    }

    pub fn byte(&mut self) -> Option<u8> {
        let mut byte = [0];
        (self.take(&mut byte) == 1).then_some(byte[0])
    }

    /// Fills `into` as far as there is something, and says how far.
    pub fn take(&mut self, into: &mut [u8]) -> usize {
        let taken = into.len().min(self.length);
        into[..taken].copy_from_slice(&self.left()[..taken]);
        self.skip(taken);
        taken
    }

    pub(crate) fn first(&self) -> Option<u8> {
        self.left().first().copied()
    }

    pub(crate) fn put(&mut self, bytes: &[u8]) -> usize {
        let taken = bytes.len().min(ROOM - self.length);
        self.bytes[self.length..][..taken].copy_from_slice(&bytes[..taken]);
        self.length += taken;
        taken
    }

    /// Drops all up to the last of these, and says true. Drops all when there is none.
    pub(crate) fn skip_past(&mut self, byte: u8) -> bool {
        let last = self.left().iter().rposition(|one| *one == byte);
        let start = last.map_or(self.length, |at| at + 1);
        self.skip(start);
        last.is_some()
    }

    pub fn clear(&mut self) {
        self.length = 0;
    }
}
