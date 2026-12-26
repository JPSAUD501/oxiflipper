// SPDX-License-Identifier: GPL-3.0-only

use crate::instruction::Instruction;

/// The program: 6,144 words of 12 bits. Two of them are packed in three bytes.
pub struct Rom {
    packed: [[u8; 3]; Self::WORDS / 2],
}

/// Why something is not the program of this chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RomFault<E> {
    /// It could not be read.
    Reading(E),
    /// It is shorter or longer than [`Rom::BYTES`].
    Size,
    /// All of its words are the same, as in a memory with nothing in it.
    Blank,
    /// It has a word that is no instruction. The chip cannot read its program as numbers, so every word has to be one.
    Unknown,
}

impl Rom {
    pub const WORDS: usize = 6_144;
    /// Of the file: two for each word, the high one first.
    pub const BYTES: usize = 2 * Self::WORDS;

    /// With no program yet.
    pub const EMPTY: Self = Self { packed: [[0; 3]; Self::WORDS / 2] };

    /// Reads the file, a piece at a time: `read` fills what it is given from this place on, and says how much there
    /// was. The upper half of each high byte is not looked at. After a fault there is no program that can be used.
    pub fn load<E>(&mut self, mut read: impl FnMut(u32, &mut [u8]) -> Result<usize, E>) -> Result<(), RomFault<E>> {
        let (mut count, mut high, mut first, mut is_blank) = (0, 0, 0, true);
        loop {
            let mut piece = [0; 128];
            let length = read(count as u32, &mut piece).map_err(RomFault::Reading)?;
            if length == 0 {
                break;
            }
            for byte in &piece[..length] {
                if count == Self::BYTES {
                    return Err(RomFault::Size);
                }
                if count % 2 == 0 {
                    high = byte & 0xF;
                } else {
                    let word = u16::from_be_bytes([high, *byte]);
                    if Instruction::decode(word).is_none() {
                        return Err(RomFault::Unknown);
                    }
                    first = if count == 1 { word } else { first };
                    is_blank &= word == first;
                    self.put(count / 2, word);
                }
                count += 1;
            }
        }
        match (count, is_blank) {
            (Self::BYTES, false) => Ok(()),
            (Self::BYTES, true) => Err(RomFault::Blank),
            _ => Err(RomFault::Size),
        }
    }

    /// The file again, to be saved.
    pub fn bytes(&self) -> impl Iterator<Item = u8> {
        self.packed.iter().flat_map(|[one, both, two]| [one >> 4, one << 4 | both >> 4, both & 0xF, *two])
    }

    fn put(&mut self, at: usize, word: u16) {
        let [high, low] = word.to_be_bytes();
        let [one, both, two] = &mut self.packed[at / 2];
        if at.is_multiple_of(2) {
            (*one, *both) = (high << 4 | low >> 4, low << 4 | *both & 0xF);
        } else {
            (*both, *two) = (*both & 0xF0 | high, low);
        }
    }

    /// None is outside of the program.
    pub(crate) fn word(&self, at: u16) -> Option<u16> {
        let [one, both, two] = self.packed.get(usize::from(at / 2))?.map(u16::from);
        Some(if at.is_multiple_of(2) { one << 4 | both >> 4 } else { (both & 0xF) << 8 | two })
    }
}
