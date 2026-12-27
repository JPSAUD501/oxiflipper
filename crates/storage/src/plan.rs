// SPDX-License-Identifier: GPL-3.0-only

//! How a change is made as one, although the card only writes a block at a time.
//!
//! A call prepares all that it can where nobody looks: data in free clusters, entries that are not in use. What
//! makes it count is then a few bytes in a few blocks, and those are the plan. The moment it is decided, the call
//! is made. From there [`Storage::settle`] carries it out, and what keeps it is the storage, not the call. So a call
//! that is dropped leaves either nothing that anyone can see, or a plan that the next call completes.
//!
//! When the power goes, most plans can stop after any of their blocks, because the one that makes the others count
//! goes last, and the one that they count by goes first. The card then has what it had or what it was to get, and at
//! most something over that every system skips.
//!
//! A few are wrong from one block on until the last one, as when a file has its new name and still the old one. Such
//! a plan is first written to a block of its own, in a hidden file of the root, where the next mount finds it. It
//! completes the plan only if that one block, the turn, was written. Before it, the plan changed nothing for anyone,
//! so another device may have used its clusters for something else, or deleted the folder that it is about. After it,
//! they are in use by the change itself. So the turn is always in a folder, in the entries that lead to the clusters,
//! and it is a block that comes out different: one that stays the same cannot tell whether it was written. A card that
//! is full can have no room for the hidden file, and then such a plan is refused.

use crate::{
    Error, Storage,
    blocks::{BLOCK, Block, Blocks, Fault},
    entry::ENTRY,
    shape::{Chain, Shape, long, word},
    table::{Freeing, Loose},
};

const MARK: &[u8; 4] = b"OXI1";
/// The mark, the sum of the rest, the serial of the card, where the writes end, how many blocks they change, and
/// which of those is the turn.
const HEAD: usize = 16;
/// The block, the place in it and the length that each write starts with.
const WRITE: usize = 7;
/// A mark on the place: the bytes go to one entry each, and not next to each other.
const SPACED: u16 = 0x8000;
/// The most blocks that a change has: a name can touch three, and moving a folder adds one to the two names.
const BLOCKS: usize = 8;
/// Where the writes have to end, because the sums of the blocks come from there on.
const LIMIT: usize = BLOCK - 8 * BLOCKS;

/// The writes of a change. It is one block, so that the card takes all of it or nothing.
pub(crate) struct Plan {
    block: Block,
    end: usize,
    /// How many blocks it writes. The same one can come twice: before the turn, and again after it.
    blocks: usize,
    /// The number of the block from which on it is wrong until the last one. Most plans have none.
    turn: Option<usize>,
    stage: Stage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Nothing counts yet.
    Open,
    Decided,
    /// It is in the hidden file, or does not need to be.
    Safe,
    /// All of it is on the card. What is left is the note in the hidden file.
    Done,
}

struct Write {
    block: u32,
    at: usize,
    apart: usize,
    /// Where its bytes are in the plan.
    start: usize,
    end: usize,
}

impl Plan {
    pub const fn new() -> Self {
        Self { block: [0; BLOCK], end: HEAD, blocks: 0, turn: None, stage: Stage::Open }
    }

    pub fn clear(&mut self) {
        self.block.fill(0);
        (self.end, self.blocks, self.turn, self.stage) = (HEAD, 0, None, Stage::Open);
    }

    /// Says that the block that was added last is the one that makes the change, and that what comes after it has to
    /// follow. The first one that says so is the turn.
    pub fn turns_here(&mut self) {
        self.turn = self.turn.or(self.blocks.checked_sub(1));
    }

    fn at(&self, start: usize) -> Option<Write> {
        let start_of_bytes = start + WRITE;
        if start_of_bytes > self.end {
            return None;
        }
        let place = word(&self.block, start + 4) as u16;
        let end = start_of_bytes + usize::from(self.block[start + 6]);
        (end <= self.end).then_some(Write {
            block: long(&self.block, start),
            at: (place & !SPACED).into(),
            apart: if place & SPACED == 0 { 1 } else { ENTRY },
            start: start_of_bytes,
            end,
        })
    }

    /// Room for some bytes of a block. Its writes stay together, so that it is written once, but nothing that comes
    /// after the turn is done before it.
    pub fn room(&mut self, block: u32, at: usize, length: usize) -> Result<&mut [u8], Error> {
        self.add(block, at as u16, length)
    }

    /// Room for the first byte of some entries in a row.
    pub fn room_apart(&mut self, block: u32, at: usize, entries: usize) -> Result<&mut [u8], Error> {
        self.add(block, at as u16 | SPACED, entries)
    }

    fn add(&mut self, block: u32, at: u16, length: usize) -> Result<&mut [u8], Error> {
        let size = WRITE + length;
        let (mut place, mut next, mut number) = (None, HEAD, 0);
        while let Some(write) = self.at(next) {
            next = self.end_of(next);
            if write.block == block && self.turn.is_none_or(|turn| number >= turn) {
                place = Some(next);
            }
            number += 1;
        }
        self.blocks += usize::from(place.is_none());
        let place = place.unwrap_or(self.end);
        // The longest change there is fits. This is for when that stops being true.
        if self.end + size > LIMIT || self.blocks > BLOCKS {
            return Err(Error::Full);
        }
        self.block.copy_within(place..self.end, place + size);
        self.end += size;
        let write = &mut self.block[place..place + size];
        write[..4].copy_from_slice(&block.to_le_bytes());
        write[4..6].copy_from_slice(&at.to_le_bytes());
        write[6] = length as u8;
        Ok(&mut write[WRITE..])
    }

    pub fn write(&mut self, block: u32, at: usize, bytes: &[u8]) -> Result<(), Error> {
        self.room(block, at, bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }

    /// Where the writes to one block end that begin at `start`.
    fn end_of(&self, start: usize) -> usize {
        let (first, mut end) = (self.at(start).map(|write| write.block), start);
        while let Some(write) = self.at(end).filter(|write| Some(write.block) == first) {
            end = write.end;
        }
        end
    }

    /// Changes one block as the writes from `start` to `end` say, those that are about it.
    fn change(&self, mut start: usize, end: usize, block: u32, here: &mut Block) {
        while let Some(write) = self.at(start).filter(|_| start < end) {
            for (n, &byte) in self.block[write.start..write.end].iter().enumerate().filter(|_| write.block == block) {
                if let Some(place) = here.get_mut(write.at + n * write.apart) {
                    *place = byte;
                }
            }
            start = write.end;
        }
    }

    /// The sum of the entries of a block that the writes from `start` to `end` touch. What a folder has next to them is
    /// about other files, and another device can change that.
    fn sum(&self, start: usize, end: usize, here: &Block) -> u32 {
        let is_touched = |entry: usize| {
            let mut next = start;
            while let Some(write) = self.at(next).filter(|_| next < end) {
                if (0..write.end - write.start).any(|n| (write.at + n * write.apart) / ENTRY == entry) {
                    return true;
                }
                next = write.end;
            }
            false
        };
        crc32(here.iter().enumerate().filter(|(at, _)| is_touched(at / ENTRY)).map(|(_, byte)| byte))
    }

    fn needs_note(&self) -> bool {
        self.turn.is_some_and(|turn| turn + 1 < self.blocks)
    }

    fn sign(&mut self, serial: u32) {
        self.block[..4].copy_from_slice(MARK);
        self.block[8..12].copy_from_slice(&serial.to_le_bytes());
        self.block[12..14].copy_from_slice(&(self.end as u16).to_le_bytes());
        (self.block[14], self.block[15]) = (self.blocks as u8, self.turn.unwrap_or(0) as u8);
        let sum = crc32(&self.block[8..]);
        self.block[4..8].copy_from_slice(&sum.to_le_bytes());
    }

    /// The plan of a note, if there is a whole one in it, and it is of this card.
    fn read(&mut self, note: &Block, serial: u32) -> bool {
        let (end, blocks) = (word(note, 12) as usize, usize::from(note[14]));
        let is_whole = note.starts_with(MARK) && long(note, 4) == crc32(&note[8..]) && long(note, 8) == serial;
        if !is_whole || end > LIMIT || blocks > BLOCKS {
            return false;
        }
        self.block = *note;
        (self.end, self.blocks, self.turn) = (end, blocks, Some(note[15].into()));
        true
    }

    /// The sums of what changes in a block, before the change and after it.
    fn sums(&mut self, number: usize) -> &mut [u8] {
        &mut self.block[BLOCK - 8 * (number + 1)..][..8]
    }
}

/// Four bits at a time: a table for eight would be 1 KB.
pub(crate) fn crc32<'a>(bytes: impl IntoIterator<Item = &'a u8>) -> u32 {
    const SUMS: [u32; 16] = {
        let mut sums = [0; 16];
        let mut n = 0;
        while n < 64 {
            let sum = if n < 16 { n as u32 } else { sums[n % 16] };
            sums[n % 16] = sum >> 1 ^ if sum & 1 == 1 { 0xedb8_8320 } else { 0 };
            n += 1;
        }
        sums
    };
    let half = |sum: u32| sum >> 4 ^ SUMS[sum as usize & 15];
    !bytes.into_iter().fold(u32::MAX, |sum, &byte| half(half(sum ^ u32::from(byte))))
}

impl<B: Blocks> Storage<B> {
    /// The change is made. What it built now belongs to the card, and what it no longer needs is freed. When it needs
    /// the hidden file and there is none, it is not made, and the error is why there is none.
    pub(crate) fn decide(&mut self, no_longer_needed: Chain) -> Result<(), Error> {
        if self.plan.needs_note() {
            self.note?;
        }
        self.plan.stage = Stage::Decided;
        self.freeing = Freeing::of(no_longer_needed);
        if !self.freeing.is_empty() {
            self.cuts = self.cuts.wrapping_add(1);
        }
        Ok(())
    }

    /// Finishes what the last call decided, and gives back what it did not get to use. In pieces, some of what is to be
    /// given back can be left, and then [`Storage::has_more`].
    pub(crate) async fn settle(&mut self) -> Result<(), Error> {
        let shape = self.finish_plan().await?;
        self.free_all(&shape).await?;
        if self.freeing.is_empty() && !self.loose.is_empty() {
            self.freeing = core::mem::replace(&mut self.loose, Loose::NOTHING).given_up();
            self.free_all(&shape).await?;
        }
        Ok(())
    }

    /// Finishes what the last call decided, as far as anybody can see it.
    pub(crate) async fn finish_plan(&mut self) -> Result<Shape, Error> {
        let shape = self.mounted()?;
        if self.plan.stage == Stage::Decided {
            if self.plan.needs_note() {
                self.sum_up(shape.serial).await?;
            }
            if let Some(note) = self.note.ok().filter(|_| self.plan.needs_note())
                && let Err(fault) = self.card.write(note, core::slice::from_ref(&self.plan.block)).await
            {
                if fault == Fault::Damaged {
                    // Nothing of the change is on the card yet, so it is as if it was never made.
                    self.plan.clear();
                    (self.freeing, self.note) = (Freeing::NOTHING, Err(Error::NoLog));
                    self.changes = self.changes.wrapping_add(1);
                }
                return Err(fault.into());
            }
            self.loose = Loose::NOTHING;
            self.plan.stage = Stage::Safe;
        }
        if self.plan.stage == Stage::Safe {
            self.carry_out().await?;
            self.plan.stage = Stage::Done;
            self.changes = self.changes.wrapping_add(1);
        }
        if self.plan.stage == Stage::Done
            && let Some(note) = self.note.ok().filter(|_| self.plan.needs_note())
        {
            self.cache.forget_blocks(note, 1);
            match self.card.zero(note, 1).await {
                // What it says is done, and a mount that reads it again has nothing to do.
                Err(Fault::Damaged) => self.note = Err(Error::NoLog),
                result => result?,
            }
        }
        self.plan.clear();
        Ok(shape)
    }

    /// Notes what each block has now and what it will have, so that a mount can tell whether the plan still fits. This
    /// is also when it shows which block is the turn.
    async fn sum_up(&mut self, serial: u32) -> Result<(), Error> {
        let (mut next, mut number) = (HEAD, 0);
        while let Some(write) = self.plan.at(next) {
            let slot = self.cache.load(&mut self.card, write.block).await?;
            let here = self.cache.change(slot);
            // It may have been written before the turn already.
            self.plan.change(HEAD, next, write.block, here);
            let end = self.plan.end_of(next);
            let before = self.plan.sum(next, end, here);
            self.plan.change(next, end, write.block, here);
            let after = self.plan.sum(next, end, here);
            if self.plan.turn == Some(number) && before == after {
                self.plan.turn = Some(number + 1);
            }
            next = end;
            let sums = self.plan.sums(number);
            sums[..4].copy_from_slice(&before.to_le_bytes());
            sums[4..].copy_from_slice(&after.to_le_bytes());
            number += 1;
        }
        self.plan.sign(serial);
        Ok(())
    }

    async fn carry_out(&mut self) -> Result<(), Error> {
        let mut next = HEAD;
        while let Some(write) = self.plan.at(next) {
            let slot = self.cache.load(&mut self.card, write.block).await?;
            let end = self.plan.end_of(next);
            self.plan.change(next, end, write.block, self.cache.change(slot));
            next = end;
            self.cache.store(&mut self.card, slot, write.block).await?;
        }
        Ok(())
    }

    /// Takes a block as the one of the hidden file, if that is what it is. A change that the power cut short after its
    /// turn is then taken up. If it did not get there, or if someone else changed the same files since, only the note is
    /// left to clear.
    pub(crate) async fn recall(&mut self, shape: &Shape, note: u32) -> Result<(), Error> {
        let slot = self.cache.load(&mut self.card, note).await?;
        let here = self.cache.get(slot);
        if !here.starts_with(MARK) && *here != [0; BLOCK] {
            return Ok(());
        }
        self.note = Ok(note);
        if !self.plan.read(here, shape.serial) {
            return Ok(());
        }
        let turn = self.plan.turn.unwrap_or(0);
        let (mut next, mut number, mut fits) = (HEAD, 0, true);
        while let Some(write) = self.plan.at(next).filter(|_| fits && number < self.plan.blocks) {
            let slot = self.cache.load(&mut self.card, write.block).await?;
            let end = self.plan.end_of(next);
            let sum = self.plan.sum(next, end, self.cache.get(slot));
            let sums = self.plan.sums(number);
            fits = number < turn || sum == long(sums, 4) || number > turn && sum == long(sums, 0);
            next = end;
            number += 1;
        }
        let is_whole = fits && number == self.plan.blocks && next == self.plan.end;
        self.plan.stage = if is_whole { Stage::Safe } else { Stage::Done };
        Ok(())
    }
}
