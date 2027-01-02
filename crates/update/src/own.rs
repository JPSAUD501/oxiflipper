// SPDX-License-Identifier: GPL-3.0-only

//! What the person set in Oxiflipper, as a file beside those that Momentum has. It lies in the flash, which another
//! firmware writes over, so a copy of the settings would have nothing of it without this.
//!
//! The device writes it right before a copy is made, because the updater has no room to read the store. It has a mark, a
//! version, the bytes as the store has them, and a sum of all of that.

use core::ops::Range;

use oxiflipper_rescue::Crc;

use crate::Reason;

/// Where it is. Momentum knows no such file and leaves it alone.
pub const OWN: &str = ".int/.oxi.settings";

const MARK: [u8; 4] = *b"OXIS";
const VERSION: u8 = 1;
const HEAD: usize = MARK.len() + 1;
const SUM: usize = 4;
/// What a sum becomes when it goes over itself too.
const WHOLE: u32 = 0x2144_df1c;

/// Gives what the store has now, in one piece or in several, and nothing when nothing was ever set.
pub type Show<'a> = dyn Fn(&mut dyn FnMut(&[u8])) + 'a;

/// Gives the whole file to `put`, a part each time. It says no when somebody set something in between: others have their
/// turn while the card writes, and then it is to be written once more.
pub fn give_own<E>(show: &Show<'_>, put: &mut dyn FnMut(&[u8]) -> Result<(), E>) -> Result<bool, E> {
    let before = sum_of(show);
    let (mut sum, mut from, mut room) = (Crc::new(), 0, [0; 128]);
    room[..MARK.len()].copy_from_slice(&MARK);
    room[MARK.len()] = VERSION;
    let mut count = HEAD;
    while count > 0 {
        sum.add(&room[..count]);
        put(&room[..count])?;
        count = part_of(show, from, &mut room);
        from += count;
    }
    put(&sum.sum().to_le_bytes())?;
    Ok(sum_of(show) == before)
}

fn sum_of(show: &Show<'_>) -> u32 {
    let mut sum = Crc::new();
    show(&mut |bytes| sum.add(bytes));
    sum.sum()
}

/// As many bytes as there is room for, from this one on.
fn part_of(show: &Show<'_>, from: usize, room: &mut [u8]) -> usize {
    let (mut at, mut count) = (0, 0);
    show(&mut |bytes| {
        let left = bytes.get((from + count).saturating_sub(at)..).unwrap_or_default();
        let taken = left.len().min(room.len() - count);
        room[count..count + taken].copy_from_slice(&left[..taken]);
        (at, count) = (at + bytes.len(), count + taken);
    });
    count
}

/// Looks whether such a file is whole, from its first byte to its last.
#[derive(Clone, Copy)]
pub struct OwnCheck {
    head: [u8; HEAD],
    length: u64,
    sum: Crc,
}

impl Default for OwnCheck {
    fn default() -> Self {
        Self::new()
    }
}

impl OwnCheck {
    pub const fn new() -> Self {
        Self { head: [0; HEAD], length: 0, sum: Crc::new() }
    }

    pub fn add(&mut self, bytes: &[u8]) {
        let from = self.length.min(HEAD as u64) as usize;
        self.head[from..].iter_mut().zip(bytes).for_each(|(place, byte)| *place = *byte);
        self.length += bytes.len() as u64;
        self.sum.add(bytes);
    }

    /// Where in the file the bytes of the store are. When a later firmware wrote it, this one is
    /// [too old](Reason::TooOld) for it.
    pub fn finish(self) -> Result<Range<u64>, Reason> {
        let [mark @ .., version] = self.head;
        if self.length < (HEAD + SUM) as u64 || mark != MARK || self.sum.sum() != WHOLE {
            return Err(Reason::Damaged);
        }
        if version != VERSION {
            return Err(Reason::TooOld(version.into()));
        }
        Ok(HEAD as u64..self.length - SUM as u64)
    }
}
