// SPDX-License-Identifier: GPL-3.0-only

//! Where a theme lies in the flash, and who writes it there.

use std::{
    cell::RefCell,
    collections::{BTreeSet, VecDeque},
    rc::Rc,
};

use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use oxiflipper_kept::{NotWritten, PAGE, Pages, Piece, Torn};
use oxiflipper_ports::{Desk, Files};
use oxiflipper_rescue::Page;
use oxiflipper_theme::{Shelf, Unused, Wanted, Wardrobe, Workshop, Writer};

const PIECES: usize = PAGE / size_of::<Piece>();

/// The pages of the flash that are for a theme. Its power can go, and then it writes nothing until it starts again.
#[derive(Clone)]
pub struct ThemePages(Rc<RefCell<Inside>>);

struct Inside {
    bytes: Vec<u8>,
    /// Pieces that cannot be read.
    torn: BTreeSet<usize>,
    /// The power goes after so many writes and erases.
    left: Option<usize>,
    is_gone: bool,
    changes: usize,
}

impl ThemePages {
    /// With what another firmware left there.
    pub(crate) fn new() -> Self {
        let bytes = (0..Self::COUNT * PAGE).map(|at| (at * 31 / 8) as u8).collect();
        Self(Rc::new(RefCell::new(Inside { bytes, torn: BTreeSet::new(), left: None, is_gone: false, changes: 0 })))
    }

    /// The power goes after so many writes and erases more. What is written then can never be read.
    pub fn cut_after(&self, changes: usize) {
        self.0.borrow_mut().left = Some(changes);
    }

    pub fn is_gone(&self) -> bool {
        self.0.borrow().is_gone
    }

    pub fn restart(&self) {
        let mut inside = self.0.borrow_mut();
        (inside.left, inside.is_gone) = (None, false);
    }

    /// How many writes and erases there were.
    pub fn changes(&self) -> usize {
        self.0.borrow().changes
    }

    /// Turns one bit of this byte.
    pub fn damage(&self, at: usize) {
        self.0.borrow_mut().bytes[at] ^= 1;
    }
}

impl Inside {
    /// What is being written when the power goes cannot be read after it.
    fn change(&mut self, pieces: std::ops::Range<usize>, set: impl FnOnce(&mut [u8])) -> Result<(), NotWritten> {
        if self.is_gone {
            return Err(NotWritten);
        }
        self.changes += 1;
        if self.left == Some(0) {
            self.is_gone = true;
            self.torn.extend(pieces);
            return Err(NotWritten);
        }
        self.left = self.left.map(|left| left - 1);
        self.torn.retain(|piece| !pieces.contains(piece));
        set(&mut self.bytes[pieces.start * 8..pieces.end * 8]);
        Ok(())
    }
}

impl Pages for ThemePages {
    const COUNT: usize = (Page::THEME.end - Page::THEME.start) as usize;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let inside = self.0.borrow();
        if inside.torn.range(from / 8..(from + into.len()).div_ceil(8)).next().is_some() {
            return Err(Torn);
        }
        into.copy_from_slice(&inside.bytes[from..from + into.len()]);
        Ok(())
    }
}

impl Shelf for ThemePages {
    fn bytes(&self) -> &'static [u8] {
        self.0.borrow().bytes.clone().leak()
    }
}

impl Writer for ThemePages {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0.borrow_mut().change(page * PIECES..(page + 1) * PIECES, |bytes| bytes.fill(0xff))?;
        yield_now().await;
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        self.0.borrow_mut().change(piece..piece + 1, |place| {
            assert_eq!(*place, [0xff; 8], "piece {piece} is written twice");
            place.copy_from_slice(bytes);
        })?;
        yield_now().await;
        Ok(())
    }
}

/// A card and the pages, for `Wardrobe::fetch`. The pages may be written until a job begins whose time counts.
pub struct ThemeShop<'d> {
    pub desk: &'d Desk,
    pub pages: ThemePages,
    /// After so many changes of the flash, for the first ones who write.
    pub jobs: RefCell<VecDeque<usize>>,
}

impl<'d> ThemeShop<'d> {
    pub fn new(desk: &'d Desk, pages: ThemePages) -> Self {
        Self { desk, pages, jobs: RefCell::default() }
    }
}

impl Workshop for ThemeShop<'_> {
    type Shelf = ThemePages;

    /// Nobody presses a key here, and a job comes in the middle: see `jobs`.
    async fn still(&self, _: bool) {}

    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let Some(changes) = self.jobs.borrow_mut().pop_front() else { return Some(work.await) };
        let job = async {
            while self.pages.changes() < changes {
                yield_now().await;
            }
        };
        if let Either::First(result) = select(work, job).await { Some(result) } else { None }
    }

    async fn take(&self, wardrobe: &Wardrobe<ThemePages>, wanted: Wanted<'_>) -> Result<(), Unused> {
        let writer = async || Ok(self.pages.clone());
        wardrobe.take(&mut Files::new(self.desk), wanted.theme, writer).await
    }
}
