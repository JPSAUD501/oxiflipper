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
    /// Where the theme goes.
    type Shelf: Shelf;

    /// Until nothing goes on whose time counts, and no key was pressed for a while: an erase stops the device for a moment.
    /// When somebody waits for the theme, `is_awaited`, the keys do not matter.
    async fn still(&self, is_awaited: bool);

    /// Goes on with it until something begins whose time counts. Then it is `None`, and what was begun is dropped.
    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T>;

    /// Does [`Wardrobe::take`] with the card and with whoever writes. It can be dropped, as that can. The code of that may
    /// have to come from somewhere first.
    async fn take(&self, wardrobe: &Wardrobe<Self::Shelf>, wanted: Wanted<'_>) -> Result<(), Unused>;
}

/// A theme on its way.
#[derive(Clone, Copy)]
pub struct Wanted<'w> {
    pub theme: &'w ThemeName,
    /// Somebody looks at the screen until it is there, or until they know why not.
    pub is_awaited: bool,
}

/// Which theme the person chose, and which one is there. One task has it written with [`fetch`](Self::fetch), whoever draws
/// asks for it with [`dress`](Self::dress), and the job by which a person changes it takes it there with the
/// [`fitting`](Self::fitting).
///
/// The screens are drawn from the bytes of the flash itself, so those only change after the one who draws let go of them.
pub struct Wardrobe<S> {
    shelf: S,
    there: RefCell<Option<Worn>>,
    /// Whoever draws has a theme that lies on the shelf.
    is_lent: Cell<bool>,
    returned: Signal<NoopRawMutex, ()>,
    fitting: Fitting,
}

/// Which theme is wanted. It knows nothing of where a theme lies, so the job by which a person changes it does not either.
pub struct Fitting {
    /// What the settings say.
    chosen: RefCell<ThemeName>,
    /// Somebody waits for this one. A theme of the same name can have other files now, so it is looked at again.
    tried: RefCell<Option<ThemeName>>,
    /// Whoever draws has not asked since something changed.
    has_news: Cell<bool>,
    news: Signal<NoopRawMutex, ()>,
    choices: Signal<NoopRawMutex, ()>,
    /// What came of the one that was tried.
    outcome: Signal<NoopRawMutex, Result<(), Unused>>,
    /// The settings say another one.
    said: Signal<NoopRawMutex, ()>,
}

impl Fitting {
    fn new(chosen: ThemeName) -> Self {
        Self {
            chosen: RefCell::new(chosen),
            tried: RefCell::new(None),
            has_news: Cell::new(true),
            news: Signal::new(),
            choices: Signal::new(),
            outcome: Signal::new(),
            said: Signal::new(),
        }
    }

    fn choose(&self, theme: &ThemeName) {
        if *self.chosen.borrow() == *theme {
            return;
        }
        *self.chosen.borrow_mut() = theme.clone();
        self.said.signal(());
        self.tell();
        if self.tried.borrow().as_ref() != Some(theme) {
            self.choices.signal(());
        }
    }

    /// Takes a theme that was just prepared to the screens, and ends when they have it. It counts for as long as the
    /// [`Trial`] is there, and after that when the settings say it by then. An empty name is the original, which the
    /// screens have once the settings say it. It is right to call this for the one that is worn too: when its files are
    /// others, they are taken.
    ///
    /// The one of before stays on the screens until the new one was looked at and has nothing wrong. When this fails, or
    /// is dropped, that one counts again. If it was written over by then, it comes back from the card.
    pub async fn try_on(&self, theme: &ThemeName) -> Result<Trial<'_>, Unused> {
        let trial = Trial::begin(self, theme);
        if !theme.as_str().is_empty() {
            self.outcome.wait().await?;
        }
        Ok(trial)
    }

    fn counts(&self, theme: &ThemeName) -> bool {
        *theme == *self.chosen.borrow() || self.tried.borrow().as_ref() == Some(theme)
    }

    fn tell(&self) {
        self.has_news.set(true);
        self.news.signal(());
    }
}

impl<S: Shelf> Wardrobe<S> {
    /// Looks what is there. It counts from the first screen on when it is the one that the person chose, and no card is
    /// needed for that.
    pub fn new(shelf: S, chosen: ThemeName) -> Self {
        Self {
            there: RefCell::new(Worn::find(&shelf)),
            shelf,
            is_lent: Cell::new(false),
            returned: Signal::new(),
            fitting: Fitting::new(chosen),
        }
    }

    /// For the job by which a person changes the theme.
    pub fn fitting(&self) -> &Fitting {
        &self.fitting
    }

    /// The theme that the settings say, and empty for the original. It does nothing when they say the same as the last
    /// time, so whoever has the settings calls this after each use of them.
    pub fn choose(&self, theme: &ThemeName) {
        self.fitting.choose(theme);
    }

    /// Until there is something to [`fetch`](Self::fetch).
    pub async fn choice(&self) {
        self.fitting.choices.wait().await;
    }

    /// Gives the theme to draw with, or None for ours, when it is another one than the last time. Nobody may draw with one
    /// after a call that gave another. So this comes before each use of a shell, and right after [`news`](Self::news).
    pub fn dress(&self, wear: impl FnOnce(Option<Theme<'static>>)) {
        if !self.fitting.has_news.replace(false) {
            return;
        }
        let there = self.there.borrow();
        let worn = there.as_ref().filter(|worn| self.fitting.counts(worn.name()));
        self.is_lent.set(worn.is_some());
        wear(worn.map(|worn| worn.theme(self.shelf.bytes())));
        self.returned.signal(());
    }

    /// Until there is something to [`dress`](Self::dress) for.
    pub async fn news(&self) {
        self.fitting.news.wait().await;
    }

    /// Takes the chosen theme from the card to the flash, unless it is there. To be called when a card is ready and after
    /// each [`choice`](Self::choice), also without a card: then whoever tries one on hears of that. When it does not work
    /// nothing is tried again by itself.
    pub async fn fetch(&self, workshop: &impl Workshop<Shelf = S>) -> Result<(), Unused> {
        let Fitting { chosen, tried, choices, outcome, .. } = &self.fitting;
        loop {
            choices.reset();
            let tried = tried.borrow().clone();
            let is_awaited = tried.is_some();
            let theme = tried.unwrap_or_else(|| chosen.borrow().clone());
            if theme.as_str().is_empty() || !is_awaited && self.digest(&theme).is_some() {
                return Ok(());
            }
            // Handed on by its place: each function that has it by value would need memory for all of it once more.
            let taking = pin!(workshop.take(self, Wanted { theme: &theme, is_awaited }));
            let work = async {
                workshop.still(is_awaited).await;
                workshop.unless_timed(taking).await
            };
            // Otherwise something came in between, and it starts over.
            if let Either::First(Some(result)) = select(pin!(work), choices.wait()).await {
                if is_awaited {
                    outcome.signal(result);
                }
                return result;
            }
        }
    }

    /// Of the theme that is there, when it is this one.
    fn digest(&self, theme: &ThemeName) -> Option<u32> {
        self.there.borrow().as_ref().filter(|worn| worn.name() == theme).map(Worn::digest)
    }

    /// Reads a theme and writes it, for a [`Workshop`]. `writer` is for the pages of the [`Shelf`]. This can be dropped, and
    /// then no theme is there, or a whole one.
    pub async fn take<W: Writer>(
        &self,
        files: &mut Files<'_>,
        theme: &ThemeName,
        writer: impl AsyncFnOnce() -> Result<W, NotWritten>,
    ) -> Result<(), Unused> {
        let mut place = None;
        let prepared = Prepared::open(files, theme, &mut place).await?;
        if self.digest(theme) != Some(prepared.digest()) {
            // Before the one that is there is let go, because nobody may give the flash, and then that one stays.
            let mut writer = writer().await?;
            self.take_off().await;
            prepared.write(files, &mut writer).await?;
            *self.there.borrow_mut() = Worn::find(&self.shelf);
        }
        self.fitting.tell();
        if self.there.borrow().is_some() { Ok(()) } else { Err(Unused::NotWritten) }
    }

    /// After this nobody draws from the flash.
    async fn take_off(&self) {
        *self.there.borrow_mut() = None;
        self.fitting.tell();
        while self.is_lent.get() {
            self.returned.wait().await;
        }
    }
}

/// A theme that somebody tries on. When this is dropped, the one that the settings say counts.
#[must_use = "it counts only until it is dropped"]
pub struct Trial<'w>(&'w Fitting);

impl<'w> Trial<'w> {
    fn begin(fitting: &'w Fitting, theme: &ThemeName) -> Self {
        fitting.outcome.reset();
        *fitting.tried.borrow_mut() = Some(theme.clone());
        fitting.choices.signal(());
        Self(fitting)
    }

    /// Until the settings say it.
    pub async fn is_chosen(self) {
        let Fitting { tried, chosen, said, .. } = self.0;
        while tried.borrow().as_ref() != Some(&*chosen.borrow()) {
            said.wait().await;
        }
    }
}

impl Drop for Trial<'_> {
    fn drop(&mut self) {
        let fitting = self.0;
        *fitting.tried.borrow_mut() = None;
        fitting.tell();
        // Either the chosen one is there, or it has to come back.
        fitting.choices.signal(());
    }
}
