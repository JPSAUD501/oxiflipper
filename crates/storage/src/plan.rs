// SPDX-License-Identifier: GPL-3.0-only

//! How a change is made as one, although the card only writes a block at a time.
//!
//! A call prepares all that it can where nobody looks: data in free clusters, entries that are not in use. What makes it
//! count is then a few words in a few blocks, and those are the plan. The moment it is decided, the call is made. From there
//! [`Volume::settle`] carries it out, and a call that is stopped leaves a plan that the next one completes.
//!
//! When the power goes, most plans can stop after any of their blocks, because the one that makes the others count goes
//! last, and the one that they count by goes first. The card then has what it had or what it was to get, and at most
//! something over that every system skips.
//!
//! A few are wrong from one block on, the turn, until the last one, as when a file has its new name and still the old one.
//! Such a plan is first written to a block of its own, in a hidden file of the root, where the next mount finds it. It
//! completes the plan only if the turn was written. Before it, the plan changed nothing for anyone, so another device may
//! have used its clusters for something else, or deleted the folder that it is about. After it, they are in use by the
//! change itself. So the turn is always in a folder, in the entries that lead to the clusters, and it is a block that comes
//! out different: one that stays the same cannot tell whether it was written. A card that is full can have no room for the
//! hidden file, and then such a plan is refused.
//!
//! The plan is that block, from the start. It has the blocks to change, each with the sums of its entries before and after,
//! and then the words that change, each with the number of its block, its place there and what it gets.

use oxiflipper_hash::Crc32;

use crate::{
    Error, Volume,
    blocks::{BLOCK, Block, Blocks},
    folder::{ARCHIVE, HIDDEN, SYSTEM},
    names::PLAN,
    numbers::{long, put_long},
    table::{BEFORE, FILE, FREEING, LOOSE, Node},
};

/// Another number for another layout. A change that waits in the one of before is not one that we can complete.
const MARK: &[u8; 4] = b"OXI2";
pub(crate) const NOTHING: Block = [0; BLOCK];
/// Where it says how many blocks and how many words it has, and the turn, which is one more than the number of that block.
const BLOCKS: usize = 12;
const WORDS: usize = 13;
const TURN: usize = 14;
const FIRST_BLOCK: usize = 16;
const FIRST_WORD: usize = FIRST_BLOCK + 12 * MOST_BLOCKS;
/// A name can touch three blocks, and moving a folder adds one to the two names. A longest name takes 42 words of these.
const MOST_BLOCKS: usize = 8;
const MOST_WORDS: usize = (BLOCK - FIRST_WORD) / 6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Nothing counts yet.
    Open,
    Decided,
    /// It is in the hidden file, or does not need to be.
    Safe,
    /// All of it is on the card. What is left is the note in the hidden file.
    Done,
}

fn block_at(plan: &Block, number: usize) -> u32 {
    long(plan, FIRST_BLOCK + 12 * (number % MOST_BLOCKS))
}

/// A word of the plan: the number of its block, its place there, and where its bytes are.
fn word_at(plan: &Block, number: usize) -> (usize, usize, usize) {
    let at = FIRST_WORD + 6 * (number % MOST_WORDS);
    (plan[at].into(), usize::from(plan[at + 1]) % 128, at + 2)
}

impl<B: Blocks> Volume<B> {
    /// Says that the block that was added last is the one that makes the change, and that what comes after it has to
    /// follow. The first one that says so is the turn.
    pub(crate) fn turns_here(&mut self) {
        let plan = &mut self.s.plan;
        if plan[TURN] == 0 {
            plan[TURN] = plan[BLOCKS];
        }
    }

    fn needs_note(&self) -> bool {
        self.s.plan[TURN] != 0 && self.s.plan[TURN] < self.s.plan[BLOCKS]
    }

    /// A word of the card in the plan, to change. It starts as what it is going to be by then. The words of a block stay
    /// together, so that it is written once, but nothing that comes after the turn is done before it.
    pub(crate) fn plan_word(&mut self, block: u32, word: usize) -> Option<&mut [u8; 4]> {
        let mut value: [u8; 4] = self.load(block)?.as_chunks().0[word % 128];
        let plan = &mut self.s.plan;
        let (blocks, words) = (usize::from(plan[BLOCKS]), usize::from(plan[WORDS]));
        let first = usize::from(plan[TURN]).saturating_sub(1);
        let mut number = first;
        while number < blocks && block_at(plan, number) != block {
            number += 1;
        }
        let mut at = words;
        for known in 0..words {
            let (of, place, bytes) = word_at(plan, known);
            if place == word && block_at(plan, of) == block {
                value.copy_from_slice(&plan[bytes..][..4]);
                if of >= first {
                    at = known;
                }
            }
        }
        // The longest change there is fits. This is for when that stops being true.
        if at == MOST_WORDS || number == MOST_BLOCKS {
            self.error = Error::Full;
            return None;
        }
        if number == blocks {
            put_long(plan, FIRST_BLOCK + 12 * number, block);
            plan[BLOCKS] += 1;
        }
        if at == words {
            plan[WORDS] += 1;
        }
        let here = &mut plan[FIRST_WORD + 6 * at..][..6];
        (here[0], here[1]) = (number as u8, word as u8);
        here[2..].copy_from_slice(&value);
        here[2..].as_chunks_mut().0.first_mut()
    }

    /// Adds to the plan what changes in an entry, to be as one that the volume has.
    pub(crate) fn plan_entry(&mut self, (block, at): (u32, usize), which: usize) -> Option<()> {
        for number in 0..8 {
            let word = self.s.e[which % 4].as_chunks::<4>().0[number];
            let place = at * 8 + number;
            if self.load(block)?.as_chunks().0[place % 128] != word {
                *self.plan_word(block, place)? = word;
            }
        }
        Some(())
    }

    /// Changes the block with this number as the plan says.
    fn apply(&mut self, number: usize) -> Option<()> {
        let block = block_at(&self.s.plan, number);
        self.change(block)?;
        for known in 0..self.s.plan[WORDS].into() {
            let (of, place, bytes) = word_at(&self.s.plan, known);
            if of == number {
                let value = [0, 1, 2, 3].map(|n| self.s.plan[bytes + n]);
                self.blocks[self.s.slot].as_chunks_mut().0[place] = value;
            }
        }
        Some(())
    }

    /// The sum of the entries that the plan touches in a block. What a folder has next to them is about other files, and
    /// another device can change that.
    fn sum_of(&mut self, number: usize) -> Option<u32> {
        let block = block_at(&self.s.plan, number);
        let mut touched = 0u32;
        for known in 0..self.s.plan[WORDS].into() {
            let (of, place, _) = word_at(&self.s.plan, known);
            if of == number {
                touched |= 1 << (place / 8);
            }
        }
        let mut sum = Crc32::new();
        for (at, entry) in self.load(block)?.as_chunks::<32>().0.iter().enumerate() {
            if touched >> at & 1 != 0 {
                sum.add(entry);
            }
        }
        Some(sum.sum())
    }

    /// The change is made. What it built now belongs to the card, and what it no longer needs is freed. When it needs
    /// the hidden file and there is none, it is not made, and the error is why there is none.
    pub(crate) fn decide(&mut self) -> Option<()> {
        if self.needs_note() && self.s.note == 0 {
            return self.no(self.s.no_note);
        }
        self.s.stage = Stage::Decided;
        self.s.n[FREEING] = self.s.n[BEFORE];
        self.changes = self.changes.wrapping_add(1);
        if self.s.n[BEFORE].count > 0 {
            self.cuts = self.cuts.wrapping_add(1);
        }
        Some(())
    }

    /// Finishes what the last call decided, and gives back what it did not get to use. In pieces, some of what is to be
    /// given back can be left, and then [`Volume::has_more`].
    pub(crate) fn settle(&mut self) -> Option<()> {
        self.finish_plan()?;
        self.free_all()?;
        if self.s.n[FREEING].count == 0 {
            self.hand(LOOSE, FREEING);
            self.s.n[LOOSE] = Node::NONE;
            self.free_all()?;
        }
        self.flush()
    }

    /// Nothing of the change is on the card yet, and something there did not take a write. So it was never made.
    fn give_up<T>(&mut self) -> Option<T> {
        if self.error == Error::Damaged {
            (self.s.plan, self.s.stage, self.s.n[FREEING]) = (NOTHING, Stage::Open, Node::NONE);
            self.changes = self.changes.wrapping_add(1);
        }
        None
    }

    /// Finishes what the last call decided, as far as anybody can see it.
    pub(crate) fn finish_plan(&mut self) -> Option<()> {
        self.mounted()?;
        if self.flush().is_none() {
            return if self.s.stage == Stage::Decided { self.give_up() } else { None };
        }
        let blocks = usize::from(self.s.plan[BLOCKS]);
        let has_note = self.needs_note() && self.s.note != 0;
        if self.s.stage == Stage::Decided {
            if has_note {
                for number in 0..blocks {
                    for when in [4, 8] {
                        let sum = self.sum_of(number)?;
                        put_long(&mut self.s.plan, FIRST_BLOCK + 12 * number + when, sum);
                        self.apply(number)?;
                    }
                }
                // None of that is for the card yet.
                self.drop_blocks(0, u32::MAX);
                self.s.plan[..4].copy_from_slice(MARK);
                put_long(&mut self.s.plan, 8, self.s.serial);
                let sum = Crc32::of(&self.s.plan[8..]);
                put_long(&mut self.s.plan, 4, sum);
                let result = self.card.write(self.s.note, core::slice::from_ref(&self.s.plan));
                if self.did(result).is_none() {
                    if self.error == Error::Damaged {
                        (self.s.note, self.s.no_note) = (0, Error::NoLog);
                    }
                    return self.give_up();
                }
            }
            (self.s.n[LOOSE], self.s.stage) = (Node::NONE, Stage::Safe);
        }
        if self.s.stage == Stage::Safe {
            for number in 0..blocks {
                self.apply(number)?;
                self.flush()?;
            }
            self.s.stage = Stage::Done;
        }
        if self.s.stage == Stage::Done && has_note && self.zero(self.s.note, 1).is_none() {
            if self.error != Error::Damaged {
                return None;
            }
            // What it says is done, and a mount that reads it again has nothing to do.
            (self.s.note, self.s.no_note) = (0, Error::NoLog);
        }
        (self.s.plan, self.s.stage) = (NOTHING, Stage::Open);
        Some(())
    }

    /// Makes the hidden file.
    pub(crate) fn make_note(&mut self) -> Option<()> {
        self.enter(PLAN)?;
        self.take(0)?;
        let block = self.block_of(self.s.n[LOOSE].first);
        self.zero(block, 1)?;
        self.make_new(HIDDEN | SYSTEM)?;
        if self.flush().is_none() {
            return self.give_up();
        }
        // It is there from here on, also when this is stopped, and then the next call completes it.
        self.s.note = block;
        self.settle()
    }

    /// Looks for the hidden file, and for the change that waits in it.
    pub(crate) fn find_note(&mut self) -> Option<()> {
        self.enter(PLAN)?;
        // Something else can have its name, and that is a file like any other.
        if !self.find()?
            || self.is_folder()
            || self.take_up(FILE).is_none()
            || self.s.n[FILE].first == 0
            || self.s.n[FILE].size != BLOCK as u64
        {
            return Some(());
        }
        if self.recall(self.block_of(self.s.n[FILE].first)).is_none() {
            // What cannot be read cannot be completed, but the rest of the card can still be used.
            if self.error != Error::Damaged {
                return None;
            }
            self.s.note = 0;
        }
        if self.s.note == 0 || self.s.stage == Stage::Open {
            self.s.plan = NOTHING;
        }
        Some(())
    }

    /// Takes a block as the one of the hidden file, if that is what it is. A change that the power cut short after its
    /// turn is then taken up. If it did not get there, or if someone else changed the same files since, only the note is
    /// left to clear.
    fn recall(&mut self, note: u32) -> Option<()> {
        self.load(note)?;
        self.s.plan = self.blocks[self.s.slot];
        let plan = &self.s.plan;
        if !plan.starts_with(MARK) {
            if plan.iter().all(|byte| *byte == 0) {
                self.s.note = note;
            }
            return Some(());
        }
        self.s.note = note;
        let blocks = usize::from(plan[BLOCKS]);
        let is_ours = long(plan, 4) == Crc32::of(&plan[8..]) && long(plan, 8) == self.s.serial;
        if !is_ours || blocks > MOST_BLOCKS || usize::from(plan[WORDS]) > MOST_WORDS {
            return Some(());
        }
        let turn = usize::from(plan[TURN]).saturating_sub(1);
        let mut fits = true;
        for number in turn..blocks {
            let sum = self.sum_of(number)?;
            let at = FIRST_BLOCK + 12 * number;
            fits &= sum == long(&self.s.plan, at + 8) || number > turn && sum == long(&self.s.plan, at + 4);
        }
        self.s.stage = if fits { Stage::Safe } else { Stage::Done };
        Some(())
    }

    /// The same for a file of somebody, to be empty.
    pub(crate) fn create_file(&mut self, path: &str) -> Option<()> {
        self.make(path, ARCHIVE)
    }
}
