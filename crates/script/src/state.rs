// SPDX-License-Identifier: GPL-3.0-only

//! What a script needs to go on that is not one of its values: where it stands, what waits, how far a collection is.
//!
//! While something works with the block of a script, that is in the memory of the program. Whoever puts the block down writes
//! it at its start, and whoever takes it up reads it from there. So the reader and the machine can take turns with a block,
//! and a script that stands still is its block and nothing else, wherever that is by then.

use crate::memory::WORD;
use crate::value::Value;

/// Goes over the words of a state in one order, to write them down or to read them back.
pub(crate) struct Words<'w> {
    left: &'w mut [[u8; WORD]],
    is_written: bool,
}

impl<'w> Words<'w> {
    pub fn new(words: &'w mut [[u8; WORD]], is_written: bool) -> Self {
        Self { left: words, is_written }
    }

    fn carry(&mut self, word: u32) -> u32 {
        debug_assert!(!self.left.is_empty(), "the state has more words than there is room for");
        let Some((place, left)) = core::mem::take(&mut self.left).split_first_mut() else { return word };
        self.left = left;
        if self.is_written {
            *place = word.to_le_bytes();
        }
        u32::from_le_bytes(*place)
    }

    pub fn size(&mut self, size: &mut usize) {
        *size = self.carry(*size as u32) as usize;
    }

    pub fn word(&mut self, word: &mut u32) {
        *word = self.carry(*word);
    }

    pub fn bytes(&mut self, bytes: &mut [u8; WORD]) {
        *bytes = self.carry(u32::from_le_bytes(*bytes)).to_le_bytes();
    }

    pub fn half(&mut self, half: &mut u16) {
        *half = self.carry(*half as u32) as u16;
    }

    pub fn is(&mut self, is: &mut bool) {
        *is = self.carry(*is as u32) != 0;
    }

    pub fn value(&mut self, value: &mut Value) {
        *value = Value::from_bits(self.carry(value.to_bits()));
    }
}
