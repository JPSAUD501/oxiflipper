// SPDX-License-Identifier: GPL-3.0-only

//! Puts blocks where the device would, with the same [`Shelf`].

use std::alloc::Layout;
use std::ops::Range;

use oxiflipper_modules::Shelf;

/// How many blocks there can be at once: `MOST` in `firmware/src/arena.rs`. The program says it in a name of a type, and
/// [`Facts`](super::facts::Facts) compares the two.
pub const MOST: usize = 32;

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
}

/// One block that somebody asks for.
#[derive(Clone, Debug)]
pub struct Ask {
    pub what: String,
    pub layout: Layout,
    pub end: End,
    /// Whether code that nobody uses goes when there is no room, as for all that asks `Store`. Who asks the arena itself
    /// gets nothing then.
    pub frees: bool,
}

/// What did not fit, and how much larger the largest place would have to be.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoRoom {
    pub what: String,
    pub lacks: usize,
}

/// The memory at one moment.
pub struct Stage {
    shelf: Shelf<MOST>,
    /// Code that is still there from before, and that nobody uses.
    unused: Vec<Range<usize>>,
}

impl Stage {
    pub fn new(whole: Range<usize>) -> Self {
        Self { shelf: Shelf::new(whole), unused: Vec::new() }
    }

    pub fn take(&mut self, ask: &Ask) -> Result<Range<usize>, NoRoom> {
        let (size, align) = (ask.layout.size(), ask.layout.align());
        let find = |shelf: &mut Shelf<MOST>| match ask.end {
            End::Low => shelf.take(size, align),
            End::High => shelf.take_last(size, align),
        };
        let mut place = find(&mut self.shelf);
        if place.is_none() && ask.frees {
            self.unused.drain(..).for_each(|code| self.shelf.give_back(&code));
            place = find(&mut self.shelf);
        }
        // When there are as many blocks as there can be, something is missing even where there is room.
        place.ok_or_else(|| NoRoom { lacks: self.lacks(&ask.what, size, align).lacks.max(1), what: ask.what.clone() })
    }

    pub fn take_all<'a>(&mut self, asks: impl IntoIterator<Item = &'a Ask>) -> Result<Vec<Range<usize>>, NoRoom> {
        asks.into_iter().map(|ask| self.take(ask)).collect()
    }

    pub fn give_back(&mut self, place: &Range<usize>) {
        self.shelf.give_back(place);
    }

    /// Nobody uses this code any more, and it stays until somebody needs its place.
    pub fn leave(&mut self, code: Range<usize>) {
        self.unused.push(code);
    }

    /// Nothing that nobody uses is in the way any more.
    pub fn forget(&mut self) {
        self.unused.drain(..).for_each(|code| self.shelf.give_back(&code));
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
    pub fn of(whole: Range<usize>, play: impl Fn(&mut Stage) -> Result<(), NoRoom>) -> Self {
        let mut stage = Stage::new(whole);
        match play(&mut stage) {
            Ok(()) => {
                let widest = stage.widest(oxiflipper_modules::ALIGN);
                Self::Left { widest, free: stage.free(), gaps: stage.gaps() }
            }
            Err(NoRoom { what, lacks }) => Self::Short { by: lacks, what },
        }
    }

    /// The same, but what is missing is how much the memory has to grow until everything has a place. It says nothing when
    /// something was there before, because more of that stays in a larger memory.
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

    fn ask(what: &str, size: usize, end: End) -> Ask {
        Ask { what: what.to_owned(), layout: Layout::from_size_align(size, 8).expect("it is small"), end, frees: false }
    }

    #[test]
    fn a_block_in_the_middle_makes_two_rooms() {
        let outcome = Outcome::of(0..100 * 8, |stage| {
            let before = stage.take(&ask("before", 40 * 8, End::High))?;
            stage.take(&ask("stays", 10 * 8, End::High))?;
            stage.give_back(&before);
            Ok(())
        });
        assert_eq!(outcome, Outcome::Left { widest: 50 * 8, free: 90 * 8, gaps: vec![50 * 8, 40 * 8] });
    }

    #[test]
    fn what_is_missing_is_what_the_memory_has_to_grow_by() {
        let all = [ask("low", 60 * 8, End::Low), ask("high", 50 * 8, End::High), ask("last", 5 * 8, End::High)];
        let play = |stage: &mut Stage| stage.take_all(&all).map(|_| ());
        let short = |by| Outcome::Short { by, what: "high".to_owned() };
        assert_eq!(Outcome::of(0..100 * 8, play), short(10 * 8));
        assert_eq!(Outcome::with_all(&(0..100 * 8), play), short(15 * 8));
    }

    #[test]
    fn code_that_nobody_uses_goes_only_for_who_asks_for_that() {
        let with = |frees| {
            Outcome::of(0..100 * 8, |stage| {
                let code = stage.take(&ask("code", 70 * 8, End::Low))?;
                stage.leave(code);
                stage.take(&Ask { frees, ..ask("rings", 50 * 8, End::High) }).map(|_| ())
            })
        };
        assert_eq!(with(true).left(), 50 * 8);
        assert_eq!(with(false).left(), -20 * 8);
    }
}
