// SPDX-License-Identifier: GPL-3.0-only

//! The file in which Metroflip kept the history of a card of Japan, before Momentum's NFC app saved a FeliCa as a whole.
//! Nobody writes it any more, so it is only read here.

use oxiflipper_files::{Error, Fault, Part};

use super::{Entry, entries};

const CARD: (&str, &str) = ("Card Type", "Japan Transit IC");
/// One more than a card has.
const MOST: usize = 0x15;

/// What the file has of a card.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Log {
    blocks: [[u8; 16]; MOST],
    count: usize,
}

impl Log {
    /// With the last one first.
    pub fn history(&self) -> impl Iterator<Item = Entry> {
        entries(self.blocks[..self.count].iter())
    }
}

/// Reads such a file, one [`Part`] after the other.
#[derive(Clone, Default, Debug)]
pub struct Loading {
    log: Log,
    is_japan: bool,
}

impl Loading {
    /// Says whether it knew the line.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        if field.key == CARD.0 {
            self.is_japan = field.value.text()? == CARD.1;
            return Ok(true);
        }
        let number = field.key.strip_prefix("Log ").and_then(|number| usize::from_str_radix(number, 16).ok());
        // An entry that is not the next one is skipped, as by Metroflip. The file that comes with it has one of those.
        let block = self.log.blocks.get_mut(self.log.count).filter(|_| number == Some(self.log.count));
        let Some(block) = block else { return Ok(false) };
        *block = field.value.bytes().all()?;
        self.log.count += 1;
        Ok(true)
    }

    pub fn finish(self) -> Result<Log, Fault> {
        if self.is_japan { Ok(self.log) } else { Err(Fault::Missing(CARD.0)) }
    }
}
