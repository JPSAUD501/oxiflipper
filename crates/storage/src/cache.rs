// SPDX-License-Identifier: GPL-3.0-only

use crate::blocks::{BLOCK, Block, Blocks, Fault};

/// One for the table, one for the folder, one for the file, and one for the copy of the table.
const SLOTS: usize = 4;
/// How much longer a block takes to write than to read. No card was measured for it.
const WRITTEN: u32 = 3;

/// The last blocks that were used. What is changed here goes to the card at once, so nothing waits in it.
pub(crate) struct Cache {
    blocks: [Block; SLOTS],
    /// Which block each one has. `None` while it is not sure, which is what makes it safe to drop a call.
    has: [Option<u32>; SLOTS],
    used: [u32; SLOTS],
    turn: u32,
    /// What went to the card and came from it, as it takes the time of whoever waits: 1 for a block that is read, and
    /// [`WRITTEN`] for one that is written. It goes round.
    pub work: u32,
}

/// A block in the cache, by its place.
#[derive(Clone, Copy)]
pub(crate) struct Slot(usize);

impl Cache {
    pub const fn new() -> Self {
        Self { blocks: [[0; BLOCK]; SLOTS], has: [None; SLOTS], used: [0; SLOTS], turn: 0, work: 0 }
    }

    pub fn forget(&mut self) {
        self.has = [None; SLOTS];
    }

    /// Forgets blocks that change on the card without going through here.
    pub fn forget_blocks(&mut self, first: u32, count: u32) {
        for has in &mut self.has {
            *has = has.filter(|block| !(first..first + count).contains(block));
        }
    }

    pub async fn load(&mut self, card: &mut impl Blocks, block: u32) -> Result<Slot, Fault> {
        let slot = match self.has.iter().position(|&has| has == Some(block)) {
            Some(slot) => slot,
            None => {
                let Slot(slot) = self.oldest();
                self.work = self.work.wrapping_add(1);
                card.read(block, core::slice::from_mut(&mut self.blocks[slot])).await?;
                self.has[slot] = Some(block);
                slot
            }
        };
        Ok(self.touched(slot))
    }

    /// A block of zeros, to fill and to [`Cache::store`].
    pub fn blank(&mut self) -> Slot {
        let Slot(slot) = self.oldest();
        self.blocks[slot].fill(0);
        self.touched(slot)
    }

    pub async fn store(&mut self, card: &mut impl Blocks, slot: Slot, block: u32) -> Result<(), Fault> {
        self.forget_blocks(block, 1);
        self.has[slot.0] = None;
        self.work = self.work.wrapping_add(WRITTEN);
        card.write(block, core::slice::from_ref(&self.blocks[slot.0])).await?;
        self.has[slot.0] = Some(block);
        Ok(())
    }

    fn oldest(&mut self) -> Slot {
        let slot = (0..SLOTS).min_by_key(|&slot| self.used[slot]).unwrap_or(0);
        self.has[slot] = None;
        Slot(slot)
    }

    fn touched(&mut self, slot: usize) -> Slot {
        self.turn = self.turn.wrapping_add(1);
        self.used[slot] = self.turn;
        Slot(slot)
    }

    pub fn get(&self, slot: Slot) -> &Block {
        &self.blocks[slot.0]
    }

    /// To change a block. Until it is stored, the cache does not count on it.
    pub fn change(&mut self, slot: Slot) -> &mut Block {
        self.has[slot.0] = None;
        &mut self.blocks[slot.0]
    }
}
