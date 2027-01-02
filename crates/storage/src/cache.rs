// SPDX-License-Identifier: GPL-3.0-only

//! The last blocks that were used. What is changed in them goes to the card with [`Volume::flush`], or when another block
//! needs the place.

use crate::{
    Error, Volume,
    blocks::{BLOCK, Block, Blocks, Fault},
};

pub(crate) const SLOTS: usize = 4;
/// How much longer a block takes to write than to read. No card was measured for it.
const WRITTEN: u32 = 3;

/// What is zeros is a slot with nothing in it.
#[derive(Clone, Copy)]
pub(crate) struct Slot {
    /// One more than the number of the block, and 0 for none.
    has: u32,
    used: u32,
    is_changed: bool,
}

impl Slot {
    pub const NOTHING: Self = Self { has: 0, used: 0, is_changed: false };
}

impl<B: Blocks> Volume<B> {
    pub(crate) fn no<T>(&mut self, error: Error) -> Option<T> {
        self.error = error;
        None
    }

    /// What the card answered.
    pub(crate) fn did(&mut self, result: Result<(), Fault>) -> Option<()> {
        match result {
            Ok(()) => Some(()),
            Err(fault) => self.no(fault.into()),
        }
    }

    /// A block, to read. It stays until three others were asked for.
    pub(crate) fn load(&mut self, block: u32) -> Option<&mut Block> {
        let mut slot = 0;
        while self.s.slots[slot].has != block + 1 {
            slot += 1;
            if slot == SLOTS {
                slot = self.oldest()?;
                self.work = self.work.wrapping_add(1);
                let result = self.card.read(block, core::slice::from_mut(&mut self.blocks[slot]));
                self.did(result)?;
                self.s.slots[slot].has = block + 1;
                break;
            }
        }
        Some(self.at_slot(slot))
    }

    fn at_slot(&mut self, slot: usize) -> &mut Block {
        self.s.turn += 1;
        self.s.slots[slot].used = self.s.turn;
        self.s.slot = slot;
        &mut self.blocks[slot]
    }

    /// A block, to change.
    pub(crate) fn change(&mut self, block: u32) -> Option<&mut Block> {
        self.load(block)?;
        let slot = self.s.slot;
        self.s.slots[slot].is_changed = true;
        Some(&mut self.blocks[slot])
    }

    /// A block that is going to be all new. It starts as zeros.
    pub(crate) fn blank(&mut self, block: u32) -> Option<&mut Block> {
        self.drop_blocks(block, 1);
        let slot = self.oldest()?;
        let here = self.at_slot(slot);
        here.fill(0);
        self.s.slots[slot].has = block + 1;
        self.change(block)
    }

    /// The slot that nobody used for the longest time, with nothing in it.
    fn oldest(&mut self) -> Option<usize> {
        for _ in 0..SLOTS {
            let mut slot = 0;
            for other in 1..SLOTS {
                if self.s.slots[other].used < self.s.slots[slot].used {
                    slot = other;
                }
            }
            if self.clean(slot).is_some() {
                self.s.slots[slot].has = 0;
                return Some(slot);
            }
            // A part of the table that the card does not take has to wait, and the others still work.
            if self.error != Error::Damaged || !self.s.slots[slot].is_changed {
                return None;
            }
            self.at_slot(slot);
        }
        None
    }

    /// Writes a slot if it was changed. The first table is the one that is read, so it is written last.
    fn clean(&mut self, slot: usize) -> Option<()> {
        let Slot { has, is_changed, .. } = self.s.slots[slot];
        if !is_changed {
            return Some(());
        }
        let block = has - 1;
        let is_table = block.wrapping_sub(self.s.table) < self.s.table_length;
        let mut copy = if is_table { self.s.tables } else { 1 };
        while copy > 0 {
            copy -= 1;
            self.work = self.work.wrapping_add(WRITTEN);
            let at = block + copy * self.s.table_length;
            let result = self.card.write(at, core::slice::from_ref(&self.blocks[slot]));
            if self.did(result).is_none() {
                // What the table and the bitmap say has to get there some day. The rest is of a change that is given up.
                let is_bitmap =
                    self.is_exfat() && block.wrapping_sub(self.s.bitmap) <= self.s.clusters / (8 * BLOCK as u32);
                if self.error == Error::Damaged && !is_table && !is_bitmap {
                    self.s.slots[slot] = Slot::NOTHING;
                }
                return None;
            }
        }
        self.s.slots[slot].is_changed = false;
        Some(())
    }

    /// Writes all that waits.
    pub(crate) fn flush(&mut self) -> Option<()> {
        let mut done = Some(());
        for slot in 0..SLOTS {
            done = done.and(self.clean(slot));
        }
        done
    }

    /// Forgets blocks that change on the card without going through here.
    pub(crate) fn drop_blocks(&mut self, first: u32, count: u32) {
        for slot in &mut self.s.slots {
            if slot.has.wrapping_sub(first + 1) < count {
                *slot = Slot::NOTHING;
            }
        }
    }

    /// Makes zeros of some blocks.
    pub(crate) fn zero(&mut self, first: u32, count: u32) -> Option<()> {
        self.drop_blocks(first, count);
        let result = self.card.zero(first, count);
        self.did(result)
    }
}
