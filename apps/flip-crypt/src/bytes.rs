// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt, ops::Range};

use oxiflipper_kit::{Files, Trouble};

/// The longest text and the longest result, in bytes. It is the same for both, so whatever a method makes goes in
/// again. It is ten times what Momentum's app takes, because the cipher of Bacon writes five letters for one.
pub const LONGEST: usize = 2560;

/// Where a method puts what it makes, one byte after the other.
pub type Put<'a> = &'a mut dyn FnMut(u8);

pub fn put_letter(letter: char, out: Put<'_>) {
    letter.encode_utf8(&mut [0; 4]).bytes().for_each(out);
}

/// Bytes that come one after the other. What has no room is left out, and then [`Bytes::is_cut`].
pub struct Bytes {
    bytes: [u8; LONGEST],
    length: usize,
    is_cut: bool,
}

impl Default for Bytes {
    fn default() -> Self {
        Self { bytes: [0; LONGEST], length: 0, is_cut: false }
    }
}

impl Bytes {
    pub const fn clear(&mut self) {
        (self.length, self.is_cut) = (0, false);
    }

    /// Something is missing, so what is here is of no use.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    /// Puts this in the place of a part. False is that there is no room, and then all is as it was.
    pub fn replace(&mut self, part: Range<usize>, with: &[u8]) -> bool {
        let end = part.start + with.len();
        let length = end + self.length - part.end;
        if length > LONGEST {
            return false;
        }
        self.bytes.copy_within(part.end..self.length, end);
        self.bytes[part.start..end].copy_from_slice(with);
        self.length = length;
        true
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
        } else {
            self.is_cut = true;
        }
    }

    pub fn extend(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.push(*byte));
    }

    /// All of a file, or as much of it as there is room for.
    pub fn add_file(&mut self, name: &str, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut from = 0;
        loop {
            let mut piece = [0; 128];
            let count = files.read(name, from, &mut piece)?;
            self.extend(&piece[..count]);
            if count == 0 || self.is_cut {
                return Ok(());
            }
            from += count as u32;
        }
    }

    /// In small letters, as hashes are written.
    pub fn hex(&mut self, bytes: &[u8]) {
        let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
        digits.for_each(|digit| self.push(b"0123456789abcdef"[usize::from(digit)]));
    }

    /// Writes itself out in hex, in capitals.
    pub fn turn_to_hex(&mut self) {
        let count = self.length.min(LONGEST / 2);
        self.is_cut |= count < self.length;
        for at in (0..count).rev() {
            [self.bytes[2 * at], self.bytes[2 * at + 1]] = hex(self.bytes[at]);
        }
        self.length = 2 * count;
    }
}

/// In capitals.
pub fn hex(byte: u8) -> [u8; 2] {
    [byte >> 4, byte & 15].map(|digit| b"0123456789ABCDEF"[usize::from(digit)])
}

/// Whether a person can read all of it.
pub fn is_text(bytes: &[u8]) -> bool {
    let can_be_read = |letter: char| !letter.is_control() || matches!(letter, '\n' | '\r' | '\t');
    str::from_utf8(bytes).is_ok_and(|text| text.chars().all(can_be_read))
}

impl fmt::Write for Bytes {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.extend(text.as_bytes());
        Ok(())
    }
}
