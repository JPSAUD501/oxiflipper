// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// The longest text that goes in, in bytes. It is twice what Momentum's app takes.
pub const LONGEST: usize = 512;

/// What a method makes. The longest is from the cipher of Bacon, which has five letters for one.
pub type Made = Bytes<{ 5 * LONGEST }>;

/// Bytes that come one after the other. What has no room is left out, so whoever does not know how much comes asks
/// [`Bytes::fits`] first.
pub struct Bytes<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

impl<const ROOM: usize> Bytes<ROOM> {
    pub const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0 }
    }

    pub const fn clear(&mut self) {
        self.length = 0;
    }

    pub const fn fits(&self, more: usize) -> bool {
        more <= ROOM - self.length
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.bytes[..self.length]
    }

    /// Empty when it is no text.
    pub fn as_str(&self) -> &str {
        str::from_utf8(self.as_slice()).unwrap_or_default()
    }

    pub fn push(&mut self, byte: u8) {
        if let Some(place) = self.bytes.get_mut(self.length) {
            *place = byte;
            self.length += 1;
        }
    }

    pub fn extend(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.push(*byte));
    }

    pub fn push_letter(&mut self, letter: char) {
        self.extend(letter.encode_utf8(&mut [0; 4]).as_bytes());
    }

    /// In small letters, as hashes are written.
    pub fn hex(&mut self, bytes: &[u8]) {
        let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
        digits.for_each(|digit| self.push(b"0123456789abcdef"[usize::from(digit)]));
    }

    /// Writes itself out in hex, in capitals.
    pub fn turn_to_hex(&mut self) {
        let digit = |digit: u8| b"0123456789ABCDEF"[usize::from(digit)];
        let count = self.length.min(ROOM / 2);
        for at in (0..count).rev() {
            let byte = self.bytes[at];
            [self.bytes[2 * at], self.bytes[2 * at + 1]] = [digit(byte >> 4), digit(byte & 15)];
        }
        self.length = 2 * count;
    }
}

/// Whether a person can read all of it.
pub fn is_text(bytes: &[u8]) -> bool {
    let can_be_read = |letter: char| !letter.is_control() || matches!(letter, '\n' | '\r' | '\t');
    str::from_utf8(bytes).is_ok_and(|text| text.chars().all(can_be_read))
}

impl<const ROOM: usize> fmt::Write for Bytes<ROOM> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.extend(text.as_bytes());
        Ok(())
    }
}
