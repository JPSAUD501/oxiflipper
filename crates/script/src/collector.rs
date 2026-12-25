// SPDX-License-Identifier: GPL-3.0-only

//! What nobody reaches any more is thrown away, a piece at a time.
//!
//! ```text
//! stack, roots   mark what the script holds
//! grey           mark what the marked blocks hold, until there is nothing new
//! slide          move each marked block down over the dead ones
//! move           give the table more or fewer places, and move the blocks to its end
//! free           list the places that are free
//! ```
//!
//! The script stands still from the first piece to the last, so nothing has to be told apart by when it was made. What is
//! done and what is left is in the [`Collection`] and in the block of the script, so the block can move in between.

use crate::memory::{
    Entry, FEWEST_FREE, HEAD, HEADROOM, Memory, NONE, PIECE, ROOT_COUNT, ROOTS, Shape, UNITS, UnitWord, WORD,
};
use crate::state::Words;
use crate::task::MOST;
use crate::value::Value;

/// The words of the stack or of a block that are looked at in one piece.
const LOOKED_AT: usize = 64;

/// In the order in which they come.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Phase {
    Rest,
    Stack,
    Roots,
    Grey,
    Slide,
    Move,
    Free,
}

const PHASES: [Phase; 7] =
    [Phase::Rest, Phase::Stack, Phase::Roots, Phase::Grey, Phase::Slide, Phase::Move, Phase::Free];

pub(crate) struct Collection {
    phase: Phase,
    /// How far the phase came, and where it puts what it moves.
    at: usize,
    to: usize,
    /// The words that are left of the block that slides.
    left: usize,
    /// The blocks that are marked and not looked into yet. Each has the next one in the place of its own number, so no
    /// depth of objects in objects takes memory here.
    grey: u16,
    /// The block that is looked into.
    block: u16,
    /// The blocks that live, and the smallest table that has a place for them.
    count: usize,
    least: usize,
    /// The words that whoever started it wants, and the places in the table.
    needed: usize,
    places: usize,
    /// Whether that was the host.
    pub is_asked: bool,
}

impl Collection {
    pub fn new() -> Self {
        Self {
            phase: Phase::Rest,
            at: 0,
            to: 0,
            left: 0,
            grey: NONE,
            block: NONE,
            count: 0,
            least: 0,
            needed: 0,
            places: 0,
            is_asked: false,
        }
    }

    pub fn carry(&mut self, words: &mut Words) {
        let mut phase = self.phase as usize;
        words.size(&mut phase);
        self.phase = PHASES.get(phase).copied().unwrap_or(Phase::Rest);
        words.size(&mut self.at);
        words.size(&mut self.to);
        words.size(&mut self.left);
        words.half(&mut self.grey);
        words.half(&mut self.block);
        words.size(&mut self.count);
        words.size(&mut self.least);
        words.size(&mut self.needed);
        words.size(&mut self.places);
        words.is(&mut self.is_asked);
    }

    #[inline(always)]
    pub fn is_over(&self) -> bool {
        self.phase == Phase::Rest
    }

    /// Whether the last one was started with these.
    pub fn was_for(&self, needed: usize, places: usize) -> bool {
        (self.needed, self.places) == (needed, places)
    }

    fn go_to(&mut self, phase: Phase, at: usize) {
        (self.phase, self.at) = (phase, at);
    }
}

impl Memory<'_> {
    /// Collects from now on, to have so many words free and so many places in the table.
    pub fn start_collection(&mut self, needed: usize, places: usize, is_asked: bool) {
        self.collection = Collection {
            phase: Phase::Stack,
            needed: needed.max(HEADROOM),
            places: places.max(FEWEST_FREE),
            is_asked,
            ..Collection::new()
        };
    }

    /// Whether the last collection found what it was for.
    pub fn has_room(&self) -> bool {
        self.room() >= self.collection.needed && self.spares >= self.collection.places
    }

    /// Goes on with the collection until the turn is over.
    pub fn collect_some(&mut self) {
        while !self.task.is_over() {
            match self.collection.phase {
                Phase::Rest => return,
                Phase::Stack => self.mark_stack(),
                Phase::Roots => self.mark_roots(),
                Phase::Grey => self.mark_grey(),
                Phase::Slide => self.slide(),
                Phase::Move => self.fit_table(),
                Phase::Free => self.list_free(),
            }
        }
    }

    fn mark_stack(&mut self) {
        let at = self.collection.at;
        let end = (at + LOOKED_AT).min(self.depth);
        for index in at..end {
            self.mark(self.stack(index));
        }
        self.add_work(LOOKED_AT);
        self.collection.at = end;
        if end == self.depth {
            self.collection.phase = Phase::Roots;
        }
    }

    fn mark_roots(&mut self) {
        for index in 0..ROOT_COUNT {
            self.mark(self.value(ROOTS + index));
        }
        for index in 0..MOST {
            self.mark(self.task.value(index));
        }
        if self.unit != NONE {
            self.mark(Value::block(self.unit));
        }
        for unit in 0..UNITS as u8 {
            let block = self.unit_block(unit);
            if block != NONE && self.unit_word(unit, UnitWord::Seen).as_int().is_some_and(|seen| seen > 0) {
                self.mark(Value::block(block));
            }
        }
        self.add_work(UNITS);
        self.collection.phase = Phase::Grey;
    }

    fn mark(&mut self, value: Value) {
        if !value.is_in_memory() {
            return;
        }
        let block = match (value.as_block(), value.as_spot()) {
            (Some(block), _) => block,
            (_, Some(spot)) => self.unit_block(spot.unit),
            _ => return,
        };
        let entry = self.entry(block);
        if HEAD + block as usize >= self.base || entry.has(Entry::MARK) || entry.is(Shape::Free) {
            return;
        }
        self.set_entry(block, entry.with(Entry::MARK));
        let head = self.head(block);
        self.set_word(head, self.collection.grey as u32 | self.word(head) & 0xffff_0000);
        self.collection.grey = block;
    }

    fn mark_grey(&mut self) {
        if self.collection.block == NONE {
            let block = self.collection.grey;
            if block == NONE {
                self.collection.go_to(Phase::Slide, self.base);
                self.collection.to = self.base;
                return;
            }
            let head = self.head(block);
            let word = self.word(head);
            self.set_word(head, block as u32 | word & 0xffff_0000);
            (self.collection.grey, self.collection.block, self.collection.at) = (word as u16, block, 0);
        }
        let (block, at) = (self.collection.block, self.collection.at);
        let words = match self.shape(block) {
            Shape::Object | Shape::Array | Shape::View | Shape::Function | Shape::Scope => self.words(block),
            Shape::Unit => 1,
            _ => 0,
        };
        let end = (at + LOOKED_AT).min(words);
        self.add_work(1 + end - at);
        // Nothing moves while it looks, so it finds the block once and not for each word.
        let start = self.head(block) + 1;
        for at in start + at..start + end {
            self.mark(self.value(at));
        }
        (self.collection.at, self.collection.block) = (end, if end == words { NONE } else { block });
    }

    fn slide(&mut self) {
        let (from, to) = (self.collection.at, self.collection.to);
        if self.collection.left > 0 {
            let piece = self.collection.left.min(PIECE);
            self.shift(from..from + piece, to);
            self.collection.left -= piece;
            (self.collection.at, self.collection.to) = (from + piece, to + piece);
            return;
        }
        if from >= self.top {
            self.top = to;
            let room = (self.size() / WORD).saturating_sub(HEAD + self.collection.least + to - self.base + self.depth);
            // The more there is to look at, the more blocks between two collections.
            let spare = self.collection.places + 24 + (to - self.base) / 16;
            let spare =
                spare.min(room.saturating_sub(self.collection.needed) / 4).max(self.collection.places).min(room);
            self.collection.to = HEAD + self.collection.least.max(self.collection.count + spare);
            self.collection.go_to(Phase::Move, 0);
            return;
        }
        self.add_work(2);
        let head = self.word(from);
        let size = (head >> 16) as usize + 1;
        let block = head as u16;
        if block != NONE && self.keeps(block, to) {
            self.collection.count += 1;
            self.collection.least = self.collection.least.max(block as usize + 1);
            if to != from {
                self.collection.left = size;
                return;
            }
            self.collection.to += size;
        }
        self.collection.at += size;
    }

    /// Whether a block stays, which then is at `to` from now on.
    fn keeps(&mut self, block: u16, to: usize) -> bool {
        let mut entry = self.entry(block);
        if !entry.has(Entry::MARK) && !entry.is(Shape::Gone) {
            if !entry.has(Entry::OWNED) {
                if entry.is(Shape::Unit) {
                    self.add_work(UNITS / 4);
                    if let Some(unit) = (0..UNITS as u8).find(|&unit| self.unit_block(unit) == block) {
                        self.set_unit_block(unit, NONE);
                    }
                }
                self.set_entry(block, Entry::FREE);
                return false;
            }
            entry = entry.into_gone();
            let next = if self.gone == NONE { Value::EMPTY } else { Value::block(self.gone) };
            self.set(block, 0, next);
            self.gone = block;
        }
        self.set_entry(block, entry.without(Entry::MARK).move_to((to - self.base) as u16));
        true
    }

    /// Moves the blocks to the end of the table, which has a place for every block and for some new ones. It grows with what
    /// is in use, and never with what was thrown away: when its places run out, there is a collection first. A block keeps
    /// its number, so the table ends at the last one that is in use, and new blocks take the lowest numbers.
    fn fit_table(&mut self) {
        let (old, new) = (self.base, self.collection.to);
        let (used, at) = (self.top - old, self.collection.at);
        if old == new || at == used {
            (self.base, self.top) = (new, new + used);
            self.forget_free();
            self.collection.go_to(Phase::Free, new - HEAD);
            return;
        }
        let end = (at + PIECE).min(used);
        let piece = if new > old { used - end..used - at } else { at..end };
        self.shift(old + piece.start..old + piece.end, new + piece.start);
        self.collection.at = end;
    }

    /// From the last place to the first, so that the first is taken first.
    fn list_free(&mut self) {
        let end = self.collection.at;
        let start = end.saturating_sub(LOOKED_AT);
        for block in (start as u16..end as u16).rev() {
            if block as usize >= self.collection.least || self.entry(block).is(Shape::Free) {
                self.release(block);
            }
        }
        self.add_work(LOOKED_AT / 2);
        self.collection.at = start;
        if start == 0 {
            self.collection.phase = Phase::Rest;
            self.is_clean = true;
            self.settle();
        }
    }
}
