// SPDX-License-Identifier: GPL-3.0-only

//! A card that is only in memory, for a trial of something else. It has room for a few small files. Blocks that have the
//! same byte all over are not worth that room, so they are zeros when they are read again.

use oxiflipper_storage::{BLOCK, Block, Blocks, Fault};

/// 16 MB, which is the least that a card can have.
const COUNT: u32 = 32 * 1024;
const MOST: usize = 16;

pub struct MemoryCard {
    /// By their numbers.
    blocks: [(u32, Block); MOST],
    used: usize,
}

impl MemoryCard {
    pub const fn new() -> Self {
        Self { blocks: [(0, [0; BLOCK]); MOST], used: 0 }
    }
}

impl Blocks for MemoryCard {
    fn start(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn count(&self) -> u32 {
        COUNT
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        for (number, into) in (first..).zip(into) {
            let kept = self.blocks[..self.used].iter().find(|(other, _)| *other == number);
            *into = kept.map_or([0; BLOCK], |(_, block)| *block);
        }
        Ok(())
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        for (number, block) in (first..).zip(from) {
            let place = self.blocks[..self.used].iter().position(|(other, _)| *other == number);
            match place {
                Some(at) => self.blocks[at].1 = *block,
                None if block.iter().all(|byte| *byte == block[0]) => {}
                None => {
                    *self.blocks.get_mut(self.used).ok_or(Fault::Damaged)? = (number, *block);
                    self.used += 1;
                }
            }
        }
        Ok(())
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        for (number, block) in &mut self.blocks[..self.used] {
            if (first..first + count).contains(number) {
                *block = [0; BLOCK];
            }
        }
        Ok(())
    }
}
