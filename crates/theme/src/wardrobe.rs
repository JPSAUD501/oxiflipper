// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    future::Future,
    pin::pin,
};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use oxiflipper_design::theme::Theme;
use oxiflipper_kept::{NotWritten, Pages, Writer};
use oxiflipper_ports::Files;

use crate::{Prepared, ThemeName, Unused, Worn};

/// The pages of the theme, for whoever draws from them.
pub trait Shelf: Pages {
    /// All of them as they are now. A [`Wardrobe`] only calls this when all of it can be read, and has nothing written
    /// before these bytes were given back.
    fn bytes(&self) -> &'static [u8];
}

/// What it takes to have a theme written.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Workshop {
    type Writer: Writer;

    /// Until nothing goes on whose time counts, and no key was pressed for a while: an erase stops the device for a moment.
    async fn still(&self);

    /// Goes on with it until something begins whose time counts. Then it is `None`, and what was begun is dropped.
    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T>;

    async fn with_card<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T;

    /// For the pages of the [`Shelf`].
    async fn writer(&self) -> Result<Self::Writer, NotWritten>;
}

/// Which theme the person chose, and which one is there. One task has it written with [`fetch`](Self::fetch), and whoever
/// draws asks for it with [`dress`](Self::dress).
///
/// The screens are drawn from the bytes of the flash itself, so those only change after the one who draws let go of them.
pub struct Wardrobe<S> {
    shelf: S,
    chosen: RefCell<ThemeName>,
    /// They chose since the last look at the card. A theme of the same name can have other files now.
    is_new: Cell<bool>,
    there: RefCell<Option<Worn>>,
    /// Whoever draws has a theme that lies on the shelf.
    is_lent: Cell<bool>,
    /// They have not asked since something changed.
    has_news: Cell<bool>,
    news: Signal<NoopRawMutex, ()>,
    returned: Signal<NoopRawMutex, ()>,
    choices: Signal<NoopRawMutex, ()>,
}

impl<S: Shelf> Wardrobe<S> {
    /// Looks what is there. It counts from the first screen on when it is the one that the
    /// person chose, and no card is needed for that.
    pub fn new(shelf: S, chosen: ThemeName) -> Self {
        Self {
            chosen: RefCell::new(chosen),
            is_new: Cell::new(false),
            there: RefCell::new(Worn::find(&shelf)),
            shelf,
            is_lent: Cell::new(false),
            has_news: Cell::new(true),
            news: Signal::new(),
            returned: Signal::new(),
            choices: Signal::new(),
        }
    }

    /// The person chose a theme, and it was prepared. An empty name is the original. It is right to call this also for the
    /// one that is worn: when its files are others, they are taken.
    pub fn choose(&self, theme: ThemeName) {
        *self.chosen.borrow_mut() = theme;
        self.is_new.set(true);
        self.tell();
        self.choices.signal(());
    }

    /// The next choice, for the one who calls [`fetch`](Self::fetch).
    pub async fn choice(&self) {
        self.choices.wait().await;
    }

    /// Gives the theme to draw with, or None for ours, when it is another one than the last time. Nobody may draw with one
    /// after a call that gave another. So this comes before each use of a shell, and right after [`news`](Self::news).
    pub fn dress(&self, wear: impl FnOnce(Option<Theme<'static>>)) {
        if !self.has_news.replace(false) {
            return;
        }
        let there = self.there.borrow();
        let worn = there.as_ref().filter(|worn| *worn.name() == *self.chosen.borrow());
        self.is_lent.set(worn.is_some());
        wear(worn.map(|worn| worn.theme(self.shelf.bytes())));
        self.returned.signal(());
    }

    /// Until there is something to [`dress`](Self::dress) for.
    pub async fn news(&self) {
        self.news.wait().await;
    }

    fn tell(&self) {
        self.has_news.set(true);
        self.news.signal(());
    }

    /// Takes the chosen theme from the card to the flash, unless it is there. To be called when a card is ready and after
    /// each [`choice`](Self::choice). It ends with ours when that does not work, and nothing is tried again by itself.
    pub async fn fetch(&self, workshop: &impl Workshop) -> Result<(), Unused> {
        loop {
            self.choices.reset();
            let chosen = self.chosen.borrow().clone();
            if chosen.as_str().is_empty() || self.digest(&chosen).is_some() && !self.is_new.get() {
                return Ok(());
            }
            // Handed on by its place: each function that has it by value would need memory for all of it once more.
            let taking = pin!(workshop.with_card(async |files| self.take(files, &chosen, workshop).await));
            let work = async {
                workshop.still().await;
                workshop.unless_timed(taking).await
            };
            // Otherwise something came in between, and it starts over.
            if let Either::First(Some(result)) = select(pin!(work), self.choices.wait()).await {
                return result;
            }
        }
    }

    /// Of the theme that is there, when it is this one.
    fn digest(&self, theme: &ThemeName) -> Option<u32> {
        self.there.borrow().as_ref().filter(|worn| worn.name() == theme).map(Worn::digest)
    }

    async fn take(&self, files: &mut Files<'_>, theme: &ThemeName, workshop: &impl Workshop) -> Result<(), Unused> {
        let taken = async {
            let mut place = None;
            let prepared = Prepared::open(files, theme, &mut place).await?;
            if self.digest(theme) == Some(prepared.digest()) {
                return Ok(());
            }
            self.take_off().await;
            prepared.write(files, &mut workshop.writer().await?).await?;
            *self.there.borrow_mut() = Worn::find(&self.shelf);
            self.tell();
            if self.there.borrow().is_some() { Ok(()) } else { Err(Unused::NotWritten) }
        };
        let taken = taken.await;
        // With the next card it is still a new choice.
        self.is_new.set(self.is_new.get() && matches!(taken, Err(Unused::Card(_))));
        taken
    }

    /// After this nobody draws from the flash.
    async fn take_off(&self) {
        *self.there.borrow_mut() = None;
        self.tell();
        while self.is_lent.get() {
            self.returned.wait().await;
        }
    }
}
