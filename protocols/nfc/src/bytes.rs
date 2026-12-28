// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use core::ops::Deref;

/// Bytes that are put together one after the other, in memory of a fixed size.
///
/// What does not fit is left out, and [`is_cut`](Self::is_cut) says so from then on. Whoever sends or keeps the bytes
/// looks at it once, so that nothing is ever sent by halves.
#[derive(Clone, Debug, Stays)]
pub struct Bytes<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: u16,
    is_cut: bool,
}

impl<const ROOM: usize> Bytes<ROOM> {
    pub const fn new() -> Self {
        const { assert!(ROOM <= u16::MAX as usize, "the length has to fit") };
        Self { bytes: [0; ROOM], length: 0, is_cut: false }
    }

    pub fn clear(&mut self) {
        self.length = 0;
        self.is_cut = false;
    }

    pub fn push(&mut self, byte: u8) {
        self.extend(&[byte]);
    }

    pub fn extend(&mut self, bytes: &[u8]) {
        let start = usize::from(self.length);
        match self.bytes.get_mut(start..start + bytes.len()) {
            Some(room) if !self.is_cut => {
                room.copy_from_slice(bytes);
                self.length += bytes.len() as u16;
            }
            _ => self.is_cut = true,
        }
    }

    /// The same for a number of bytes that is known when this is built, so they are moved by words. `extend` calls the copy of
    /// any length, which took 141 instructions for 16 bytes, and a card has about 5,000 for all of an answer.
    pub fn put<const COUNT: usize>(&mut self, bytes: &[u8; COUNT]) {
        let start = usize::from(self.length);
        match self.bytes.get_mut(start..).and_then(|rest| rest.first_chunk_mut()) {
            Some(room) if !self.is_cut => {
                *room = *bytes;
                self.length += COUNT as u16;
            }
            _ => self.is_cut = true,
        }
    }

    pub const fn len(&self) -> usize {
        self.length as usize
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Whether more was put in than there is room for.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    /// Lets `write` fill the first `length` bytes, which are then all there is.
    pub(crate) fn fill(&mut self, length: usize, write: impl FnOnce(&mut [u8])) {
        self.clear();
        match self.bytes.get_mut(..length) {
            Some(room) => {
                write(room);
                self.length = length as u16;
            }
            None => self.is_cut = true,
        }
    }

    pub(crate) fn last_mut(&mut self) -> Option<&mut u8> {
        self.bytes[..usize::from(self.length)].last_mut()
    }

    pub(crate) fn get_mut(&mut self, at: usize) -> Option<&mut u8> {
        self.bytes[..usize::from(self.length)].get_mut(at)
    }
}

impl<const ROOM: usize> Default for Bytes<ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROOM: usize> Deref for Bytes<ROOM> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }
}

impl<const ROOM: usize> PartialEq for Bytes<ROOM> {
    fn eq(&self, other: &Self) -> bool {
        self[..] == other[..] && self.is_cut == other.is_cut
    }
}

impl<const ROOM: usize> Eq for Bytes<ROOM> {}
