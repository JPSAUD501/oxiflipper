// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Files, Over, Trouble};
use oxiflipper_voice::LONGEST;

/// What Momentum's app keeps: the text, a zero, and up to 256 bytes that mean nothing.
const FILE: &str = "message.txt";
const SIZE: usize = LONGEST + 1;

/// What is said, as long as one speech can be.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Text {
    bytes: [u8; LONGEST],
    length: usize,
}

impl Text {
    pub const EMPTY: Self = Self { bytes: [0; LONGEST], length: 0 };

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or("")
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// None of a letter is there when there is no room for all of it.
    fn push(&mut self, letter: char) -> bool {
        let Some(place) = self.bytes[self.length..].get_mut(..letter.len_utf8()) else { return false };
        letter.encode_utf8(place);
        self.length += letter.len_utf8();
        true
    }

    /// A text up to its first zero, in one line. Of one that is too long it is the words that fit.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut text = Self::EMPTY;
        let bytes = bytes.split(|byte| *byte == 0).next().unwrap_or(&[]);
        let letters = bytes.utf8_chunks().flat_map(|chunk| chunk.valid().chars());
        for letter in letters.map(|letter| if letter.is_control() { ' ' } else { letter }) {
            if letter == ' ' && (text.is_empty() || text.as_str().ends_with(' ')) {
                continue;
            }
            if !text.push(letter) {
                if letter != ' ' {
                    text.length = text.as_str().rfind(' ').unwrap_or(text.length);
                }
                break;
            }
        }
        text.length = text.as_str().trim_end().len();
        text
    }

    /// The beginning of any file, when it can be read.
    pub fn open(files: &mut dyn Files, name: &str) -> Result<Self, Trouble> {
        // There may be many empty lines and spaces in it, which come to one space each.
        let mut bytes = [0; 4 * SIZE];
        let count = files.read(name, 0, &mut bytes)?;
        let is_cut = count == bytes.len();
        let end = bytes.iter().rposition(u8::is_ascii_whitespace).filter(|_| is_cut).unwrap_or(count);
        Ok(Self::from_bytes(&bytes[..end]))
    }

    /// The one from the last time, or an empty one.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut bytes = [0; SIZE];
        files.read(FILE, 0, &mut bytes).map_or(Self::EMPTY, |count| Self::from_bytes(&bytes[..count]))
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut bytes = [0; SIZE];
        bytes[..self.length].copy_from_slice(&self.bytes[..self.length]);
        let mut rest = &bytes[..];
        files.save(FILE, Over::Itself, &mut |piece| {
            let (now, later) = rest.split_at(rest.len().min(piece.len()));
            piece[..now.len()].copy_from_slice(now);
            rest = later;
            now.len()
        })
    }
}
