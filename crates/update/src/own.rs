// SPDX-License-Identifier: GPL-3.0-only

//! What the person set in Oxiflipper, as a file beside those that Momentum has. It lies in the flash, which another
//! firmware writes over, so a copy of the settings would have nothing of it without this.
//!
//! The device writes it right before a copy is made, because the updater has no room to read the store. It has a mark, a
//! version, the bytes as the store has them, and a sum of all of that.

use core::ops::Range;

use oxiflipper_rescue::{Crc, Path};
use oxiflipper_storage::{Error, File};

use crate::{Files, Reason, SETTINGS};

/// Where it is. Momentum knows no such file and leaves it alone.
pub const OWN: &str = ".int/.oxi.settings";

const MARK: [u8; 4] = *b"OXIS";
const VERSION: u8 = 1;
const HEAD: usize = MARK.len() + 1;
const SUM: usize = 4;
/// What a sum becomes when it goes over itself too.
const WHOLE: u32 = 0x2144_df1c;

/// Writes it. `show` gives what the store has now, in one piece or in several, and nothing when nothing was ever set.
pub async fn write_own<F: Files>(
    files: &mut F,
    show: &dyn Fn(&mut dyn FnMut(&[u8])),
    room: &mut [u8],
) -> Result<(), Error> {
    match files.make_folder(SETTINGS).await {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(error),
    }
    let new = Path::of(&[OWN, ".new"]).ok_or(Error::BadName)?;
    loop {
        match files.delete(&new).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
        let mut file = files.create(&new).await?;
        let (mut at, before) = (0, sum_of(show));
        let mut sum = Crc::new();
        for part in [&MARK[..], &[VERSION]] {
            sum.add(part);
            put(files, &mut file, &mut at, part).await?;
        }
        let mut from = 0;
        loop {
            let count = part_of(show, from, room);
            if count == 0 {
                break;
            }
            sum.add(&room[..count]);
            put(files, &mut file, &mut at, &room[..count]).await?;
            from += count;
        }
        // Others have their turn while the card writes, and could have set something in between.
        if sum_of(show) == before {
            put(files, &mut file, &mut at, &sum.sum().to_le_bytes()).await?;
            return files.replace(&new, OWN).await;
        }
    }
}

async fn put<F: Files>(files: &mut F, file: &mut File, at: &mut u64, mut bytes: &[u8]) -> Result<(), Error> {
    while !bytes.is_empty() {
        let count = files.write(file, *at, bytes).await?;
        if count == 0 {
            return Err(Error::Full);
        }
        *at += count as u64;
        bytes = &bytes[count..];
    }
    Ok(())
}

fn sum_of(show: &dyn Fn(&mut dyn FnMut(&[u8]))) -> u32 {
    let mut sum = Crc::new();
    show(&mut |bytes| sum.add(bytes));
    sum.sum()
}

/// As many bytes as there is room for, from this one on.
fn part_of(show: &dyn Fn(&mut dyn FnMut(&[u8])), from: usize, room: &mut [u8]) -> usize {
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
