// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Uuid;

/// The most bytes that a command has after its number and its length.
const MOST: usize = 255;

/// A command as the second core reads it: its number, the length of the rest, and the rest. There is one, and each command
/// is written over the one before.
#[derive(Debug)]
pub struct Packet {
    bytes: [u8; 3 + MOST],
    length: usize,
}

impl Packet {
    pub const EMPTY: Self = Self { bytes: [0; 3 + MOST], length: 0 };

    /// Another command begins here.
    #[inline(never)]
    pub(crate) fn start(&mut self, number: u16) -> &mut Self {
        let [low, high] = number.to_le_bytes();
        [self.bytes[0], self.bytes[1], self.bytes[2]] = [low, high, 0];
        self.length = 3;
        self
    }

    pub const fn number(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0], self.bytes[1]])
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or(&[])
    }

    /// What is long is cut into pieces before this, so it always fits.
    #[inline(never)]
    pub(crate) fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        let end = self.length + bytes.len();
        debug_assert!(end <= self.bytes.len());
        if let Some(room) = self.bytes.get_mut(self.length..end) {
            room.copy_from_slice(bytes);
            self.length = end;
            self.bytes[2] = (end - 3) as u8;
        }
        self
    }

    #[inline(never)]
    pub(crate) fn byte(&mut self, byte: u8) -> &mut Self {
        self.bytes(&[byte])
    }

    #[inline(never)]
    pub(crate) fn word(&mut self, word: u16) -> &mut Self {
        self.bytes(&word.to_le_bytes())
    }

    #[inline(never)]
    pub(crate) fn long(&mut self, long: u32) -> &mut Self {
        self.bytes(&long.to_le_bytes())
    }

    /// The length first, in one byte.
    #[inline(never)]
    pub(crate) fn counted(&mut self, bytes: &[u8]) -> &mut Self {
        self.byte(bytes.len() as u8).bytes(bytes)
    }

    /// Which of the two kinds it is first.
    pub(crate) fn uuid(&mut self, uuid: Uuid) -> &mut Self {
        match uuid {
            Uuid::Short(number) => self.byte(1).word(number),
            Uuid::Long(number) => self.byte(2).bytes(&number.to_le_bytes()),
        }
    }
}
