// SPDX-License-Identifier: GPL-3.0-only

//! Puts blocks where the device would, with the same [`Shelf`].

use std::alloc::Layout;
use std::collections::BTreeMap;
use std::ops::Range;

use oxiflipper_modules::Shelf;

/// How many blocks there can be at once: `MOST` in `firmware/src/arena.rs`. The program says it in a name of a type, and
/// [`Facts`](super::facts::Facts) compares the two.
pub const MOST: usize = 32;
/// The same for what stays: `APART` there.
pub const APART: usize = 1_224;

/// The least that the memory grows by while this looks for how much is missing.
const STEP: usize = 8;
/// Nothing that is missing more than this fits by growing. Then there are too many blocks.
const LARGEST: usize = 1 << 20;

/// Who has the memory at one end and at the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// `Arena::block`: the lowest place where it fits.
    Low,
    /// `Arena::block_beside`: the highest one.
    High,
    /// `Arena::block_apart`: at the start, where nothing of the others is. All of them have to fit there.
    Apart,
    /// `Movable`: as what is beside, and it goes up whenever it can.
    Moves,
}

impl End {
    pub const fn said(self) -> &'static str {
        match self {
            Self::Low => "the start",
            Self::High => "the end",
            Self::Apart => "what is apart",
            Self::Moves => "the end, and moves",
        }
    }
}

/// One block that somebody asks for.
#[derive(Clone, Debug)]
pub struct Ask {
    pub what: String,
    pub layout: Layout,
    pub end: End,
}

/// What did not fit, and how much larger the largest place would have to be.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoRoom {
    pub what: String,
    pub lacks: usize,
}

/// The memory at one moment.
pub struct Stage {
    shelf: Shelf<MOST, APART>,
    /// Each has the number of its [`Block`].
    blocks: BTreeMap<usize, (Range<usize>, End)>,
    /// Code that is still there from before, and that nobody uses. That of the longest ago comes first.
    unused: Vec<Block>,
    last: usize,
}

/// A block that somebody has until it is [given back](Stage::give_back).
#[must_use = "its place is taken until it is given back"]
#[derive(Debug)]
pub struct Block(usize);

impl Stage {
    pub fn new(whole: Range<usize>) -> Self {
        Self { shelf: Shelf::new(whole), blocks: BTreeMap::new(), unused: Vec::new(), last: 0 }
    }

    /// As `Arena::find`.
    pub fn take(&mut self, ask: &Ask) -> Result<Block, NoRoom> {
        let (size, align) = (ask.layout.size(), ask.layout.align());
        self.move_up();
        let find = |shelf: &mut Shelf<MOST, APART>| match ask.end {
            End::Low => shelf.take(size, align),
            End::High | End::Moves => shelf.take_last(size, align),
            End::Apart => shelf.take_apart(size, align),
        };
        let place = loop {
            let place = find(&mut self.shelf);
            if place.is_some() || self.unused.is_empty() {
                break place;
            }
            let unused = self.unused.remove(0);
            self.give_back(unused);
        };
        let Some(place) = place else {
            // When there are as many blocks as there can be, something is missing even where there is room.
            return Err(NoRoom { lacks: self.lacks(&ask.what, size, align).lacks.max(1), what: ask.what.clone() });
        };
        self.last += 1;
        self.blocks.insert(self.last, (place, ask.end));
        Ok(Block(self.last))
    }

    /// As `Arena::move_up`.
    fn move_up(&mut self) {
        let moves = self.blocks.iter().filter(|(_, (_, end))| *end == End::Moves);
        let these: Vec<_> = moves.map(|(number, _)| Block(*number)).collect();
        self.rise(&these);
    }

    /// Nobody has an address of what is in these, so they go as high as they can.
    pub fn rise(&mut self, these: &[Block]) {
        let mut is_still = false;
        while !is_still {
            is_still = true;
            for Block(number) in these {
                let Some((place, _)) = self.blocks.get_mut(number) else { continue };
                let higher = self.shelf.raise(place, oxiflipper_modules::ALIGN);
                is_still &= higher == *place;
                *place = higher;
            }
        }
    }

    /// Each that gets a place is in `blocks`, also when one after it gets none.
    pub fn take_all<'a>(
        &mut self,
        asks: impl IntoIterator<Item = &'a Ask>,
        blocks: &mut Vec<Block>,
    ) -> Result<(), NoRoom> {
        for ask in asks {
            blocks.push(self.take(ask)?);
        }
        Ok(())
    }

    pub fn give_back(&mut self, Block(number): Block) {
        if let Some((place, _)) = self.blocks.remove(&number) {
            self.shelf.give_back(&place);
        }
    }

    pub fn give_all_back(&mut self, blocks: &mut Vec<Block>) {
        blocks.drain(..).for_each(|block| self.give_back(block));
    }

    /// Nobody uses this code any more, and it stays until somebody needs its place.
    pub fn leave(&mut self, code: Block) {
        self.unused.push(code);
    }

    /// As `Store::forget_codes`, and then `Arena::make_widest`.
    pub fn forget(&mut self) {
        for unused in std::mem::take(&mut self.unused) {
            self.give_back(unused);
        }
        self.move_up();
    }

    /// Whether as much as this is left in one piece, for who takes all that there is.
    pub fn leaves(&mut self, bytes: usize) -> Result<(), NoRoom> {
        if bytes > 0 {
            self.forget();
        }
        let left = self.lacks("what has to be left", bytes, oxiflipper_modules::ALIGN);
        if left.lacks > 0 { Err(left) } else { Ok(()) }
    }

    /// The largest block that could still come.
    pub fn widest(&self, align: usize) -> usize {
        self.shelf.widest(align)
    }

    pub fn free(&self) -> usize {
        self.shelf.free()
    }

    /// What to say when something of this size has no place.
    pub fn lacks(&self, what: &str, size: usize, align: usize) -> NoRoom {
        NoRoom { what: what.to_owned(), lacks: size.saturating_sub(self.widest(align)) }
    }

    /// Where there is something free, the lowest first.
    pub fn gaps(&self) -> Vec<usize> {
        self.shelf.gaps().map(|gap| gap.len()).collect()
    }
}

/// How a moment ends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Everything has its place, and one more block could be as large as this.
    Left { widest: usize, free: usize, gaps: Vec<usize> },
    /// So much is missing, and this is the first that gets none.
    Short { by: usize, what: String },
}

impl Outcome {
    /// Below zero when something is missing. The least is the tightest.
    pub fn left(&self) -> i64 {
        match self {
            Self::Left { widest, .. } => *widest as i64,
            Self::Short { by, .. } => -(*by as i64),
        }
    }

    /// Plays it in this memory. What is missing is what the largest place lacks for the first block that has none.
    fn of(whole: Range<usize>, play: impl Fn(&mut Stage) -> Result<(), NoRoom>) -> Self {
        let mut stage = Stage::new(whole);
        match play(&mut stage) {
            Ok(()) => {
                stage.forget();
                let widest = stage.widest(oxiflipper_modules::ALIGN);
                Self::Left { widest, free: stage.free(), gaps: stage.gaps() }
            }
            Err(NoRoom { what, lacks }) => Self::Short { by: lacks, what },
        }
    }

    /// The same, but what is missing is how much the memory has to grow until everything has a place.
    pub fn with_all(whole: &Range<usize>, play: impl Fn(&mut Stage) -> Result<(), NoRoom>) -> Self {
        let in_one = |more: usize| Self::of(whole.start..whole.end + more, &play);
        let Self::Short { what, .. } = in_one(0) else { return in_one(0) };
        let (mut short, mut enough) = (0, LARGEST);
        while enough - short > STEP {
            let middle = (short + enough) / 2 / STEP * STEP;
            if in_one(middle).left() >= 0 { enough = middle } else { short = middle }
        }
        Self::Short { by: enough, what }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 places of 8 bytes, beside what is apart.
    const WHOLE: Range<usize> = 0..APART + 100 * 8;

    fn ask(what: &str, size: usize, end: End) -> Ask {
        Ask { what: what.to_owned(), layout: Layout::from_size_align(size, 8).expect("it is small"), end }
    }

    #[test]
    fn a_block_in_the_middle_makes_two_rooms() {
        let outcome = Outcome::of(WHOLE, |stage| {
            let before = stage.take(&ask("before", 40 * 8, End::High))?;
            let _stays = stage.take(&ask("stays", 10 * 8, End::High))?;
            stage.give_back(before);
            Ok(())
        });
        assert_eq!(outcome, Outcome::Left { widest: 50 * 8, free: 90 * 8, gaps: vec![50 * 8, 40 * 8] });
    }

    #[test]
    fn what_is_missing_is_what_the_memory_has_to_grow_by() {
        let all = [ask("low", 60 * 8, End::Low), ask("high", 50 * 8, End::High), ask("last", 5 * 8, End::High)];
        let play = |stage: &mut Stage| stage.take_all(&all, &mut Vec::new());
        let short = |by| Outcome::Short { by, what: "high".to_owned() };
        assert_eq!(Outcome::of(WHOLE, play), short(10 * 8));
        assert_eq!(Outcome::with_all(&WHOLE, play), short(15 * 8));
    }

    #[test]
    fn code_that_nobody_uses_goes_when_its_place_is_needed() {
        let with = |size| {
            Outcome::of(WHOLE, |stage| {
                let code = stage.take(&ask("code", 70 * 8, End::Low))?;
                stage.leave(code);
                stage.take(&ask("rings", size, End::High)).map(|_| ())
            })
        };
        assert_eq!(with(50 * 8).left(), 50 * 8);
        assert_eq!(with(110 * 8).left(), -10 * 8);
    }
}
