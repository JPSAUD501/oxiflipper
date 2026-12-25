// SPDX-License-Identifier: GPL-3.0-only

//! How a change is made as one, although the card only writes a block at a time.
//!
//! A call prepares all that it can where nobody looks: data in free clusters, entries that are not in use. What
//! makes it count is then a few bytes in a few blocks, and those are the plan. The moment it is decided, the call
//! is made. From there [`Storage::settle`] carries it out, and what keeps it is the storage, not the call. So a call
//! that is dropped leaves either nothing that anyone can see, or a plan that the next call completes.
//!
//! For when the power goes, a plan of more than one block is first written to a block of its own, in a hidden file
//! of the root. The next mount finds it there. A card that is full can have no room for that file. Then a plan is
//! carried out only if it is right after each of its blocks, which most are, because the block that makes the others
//! count goes last, and the one that they count by goes first.

use crate::{
    Error, Storage,
    blocks::{BLOCK, Block, Blocks},
    entry::ENTRY,
    shape::{Chain, Shape, long, word},
    table::{Freeing, Loose},
};

const MARK: &[u8; 4] = b"OXI1";
/// The mark, the sum of the rest, the serial of the card, where the writes end, and how many blocks they change.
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
    blocks: usize,
    /// Halfway it would be wrong, and not only leave something over that every system skips.
    is_one: bool,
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
        Self { block: [0; BLOCK], end: HEAD, blocks: 0, is_one: false, stage: Stage::Open }
    }

    pub fn clear(&mut self) {
        self.block.fill(0);
        (self.end, self.blocks, self.is_one, self.stage) = (HEAD, 0, false, Stage::Open);
    }

    /// Says that its blocks are only right together.
    pub fn stands_together(&mut self) {
        self.is_one = true;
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

    /// Room for some bytes of a block. The writes of a block stay together, so that it is written once.
    pub fn room(&mut self, block: u32, at: usize, length: usize) -> Result<&mut [u8], Error> {
        self.add(block, at as u16, length)
    }

    /// Room for the first byte of some entries in a row.
    pub fn room_apart(&mut self, block: u32, at: usize, entries: usize) -> Result<&mut [u8], Error> {
        self.add(block, at as u16 | SPACED, entries)
    }

    fn add(&mut self, block: u32, at: u16, length: usize) -> Result<&mut [u8], Error> {
        let size = WRITE + length;
        let (mut place, mut next) = (None, HEAD);
        while let Some(write) = self.at(next) {
            next = write.end;
            if write.block == block {
                place = Some(next);
            }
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

    /// Changes one block as the plan says, from the write at `start`. Gives where the next block starts.
    fn change(&self, mut start: usize, here: &mut Block) -> usize {
        let first = self.at(start).map(|write| write.block);
        while let Some(write) = self.at(start).filter(|write| Some(write.block) == first) {
            for (n, &byte) in self.block[write.start..write.end].iter().enumerate() {
                if let Some(place) = here.get_mut(write.at + n * write.apart) {
                    *place = byte;
                }
            }
            start = write.end;
        }
        start
    }

    fn needs_note(&self) -> bool {
        self.blocks > 1
    }

    fn sign(&mut self, serial: u32) {
        self.block[..4].copy_from_slice(MARK);
        self.block[8..12].copy_from_slice(&serial.to_le_bytes());
        self.block[12..14].copy_from_slice(&(self.end as u16).to_le_bytes());
        self.block[14] = self.blocks as u8;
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
        (self.end, self.blocks) = (end, blocks);
        true
    }

    /// The sums of a block before the change and after it.
    fn sums(&mut self, number: usize) -> &mut [u8] {
        &mut self.block[BLOCK - 8 * (number + 1)..][..8]
    }
}

/// Four bits at a time: a table for eight would be 1 KB.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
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
    !bytes.iter().fold(u32::MAX, |sum, &byte| half(half(sum ^ u32::from(byte))))
}

impl<B: Blocks> Storage<B> {
    /// The change is made. What it built now belongs to the card, and what it no longer needs is freed. When it needs
    /// the hidden file and there is none, it is not made, and the error is why there is none.
    pub(crate) fn decide(&mut self, no_longer_needed: Chain) -> Result<(), Error> {
        if self.plan.is_one && self.plan.needs_note() {
            self.note?;
        }
        self.plan.stage = Stage::Decided;
        self.loose = Loose::NOTHING;
        self.freeing = Freeing::of(no_longer_needed);
        Ok(())
    }

    /// Finishes what the last call decided, and gives back what it did not get to use.
    pub(crate) async fn settle(&mut self) -> Result<(), Error> {
        let shape = self.shape.ok_or(Error::Gone)?;
        if self.plan.stage == Stage::Decided {
            if let Some(note) = self.note.ok().filter(|_| self.plan.needs_note()) {
                self.sum_up(shape.serial).await?;
                self.card.write(note, core::slice::from_ref(&self.plan.block)).await?;
            }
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
            self.card.zero(note, 1).await?;
        }
        self.plan.clear();
        self.free_all(&shape).await?;
        if !self.loose.is_empty() {
            self.freeing = core::mem::replace(&mut self.loose, Loose::NOTHING).given_up();
        }
        self.free_all(&shape).await
    }

    /// Notes what each block has now and what it will have, so that a mount can tell whether the plan still fits.
    async fn sum_up(&mut self, serial: u32) -> Result<(), Error> {
        let (mut next, mut number) = (HEAD, 0);
        while let Some(write) = self.plan.at(next) {
            let slot = self.cache.load(&mut self.card, write.block).await?;
            let here = self.cache.change(slot);
            let before = crc32(here);
            next = self.plan.change(next, here);
            let after = crc32(here);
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
            next = self.plan.change(next, self.cache.change(slot));
            self.cache.store(&mut self.card, slot, write.block).await?;
        }
        Ok(())
    }

    /// Takes a block as the one of the hidden file, if that is what it is. A change that the power cut short is then
    /// taken up, as if it was decided just now. If someone else changed one of its blocks since, the card is no longer
    /// what the plan was made for, and only the note is left to clear.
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
        let (mut next, mut number, mut fits) = (HEAD, 0, true);
        while let Some(write) = self.plan.at(next).filter(|_| fits && number < self.plan.blocks) {
            let slot = self.cache.load(&mut self.card, write.block).await?;
            let sum = crc32(self.cache.get(slot));
            let sums = self.plan.sums(number);
            fits = sum == long(sums, 0) || sum == long(sums, 4);
            while let Some(same) = self.plan.at(next).filter(|same| same.block == write.block) {
                next = same.end;
            }
            number += 1;
        }
        let is_whole = fits && number == self.plan.blocks && next == self.plan.end;
        self.plan.stage = if is_whole { Stage::Safe } else { Stage::Done };
        Ok(())
    }
}
