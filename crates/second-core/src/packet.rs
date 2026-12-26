// SPDX-License-Identifier: GPL-3.0-only

/// The most bytes that a command has after its number and its length.
const MOST: usize = 255;

/// A command as the second core reads it: its number, the length of the rest, and the rest.
#[derive(Clone)]
pub struct Packet {
    bytes: [u8; 3 + MOST],
    length: usize,
}

impl Packet {
    pub(crate) const fn new(number: u16) -> Self {
        let mut bytes = [0; 3 + MOST];
        [bytes[0], bytes[1]] = number.to_le_bytes();
        Self { bytes, length: 3 }
    }

    pub const fn number(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0], self.bytes[1]])
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or(&[])
    }

    /// What is long is cut into pieces before this, so it always fits.
    pub(crate) fn bytes(mut self, bytes: &[u8]) -> Self {
        let end = self.length + bytes.len();
        debug_assert!(end <= self.bytes.len());
        if let Some(room) = self.bytes.get_mut(self.length..end) {
            room.copy_from_slice(bytes);
            self.length = end;
            self.bytes[2] = (end - 3) as u8;
        }
        self
    }

    pub(crate) fn byte(self, byte: u8) -> Self {
        self.bytes(&[byte])
    }

    pub(crate) fn word(self, word: u16) -> Self {
        self.bytes(&word.to_le_bytes())
    }

    pub(crate) fn long(self, long: u32) -> Self {
        self.bytes(&long.to_le_bytes())
    }

    /// The length first, in one byte.
    pub(crate) fn counted(self, bytes: &[u8]) -> Self {
        self.byte(bytes.len() as u8).bytes(bytes)
    }
}
