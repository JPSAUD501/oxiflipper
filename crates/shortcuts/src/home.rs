// SPDX-License-Identifier: GPL-3.0-only

//! Keeps the card and the screens the same. The screens have what the person chose in memory and never wait for the card.
//! One task has the files. Between the two is a [`Table`], with one thing on it at a time. What is large has a place only
//! while it goes from one to the other: see [`Places`].

use core::{
    cell::RefCell,
    convert::Infallible,
    future::{Future, pending, poll_fn},
    mem::{replace, swap},
    ops::DerefMut,
    task::Poll,
};

use embassy_futures::select::{Either, select};
use oxiflipper_ports::WakerSlot;
use oxiflipper_services::{calendar::Stamp, record::Record};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;
use oxiflipper_ui::{Arrows, AtHome, Dolphin, Edit, Favorites};

/// One of the two lists that are kept row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum List {
    Favorites,
    Menu,
}

/// Where something large is for as long as it is on the table, or somebody has it from there.
pub trait Places {
    type Place<T: Unpin>: DerefMut<Target = T>;

    /// None when there is no room for it now.
    fn place<T: Unpin>(&self, make: impl FnOnce() -> T) -> Option<Self::Place<T>>;

    /// Until it makes sense to ask again.
    fn wait(&self) -> impl Future<Output = ()>;
}

/// Where the one who has the files and the one who has the screens leave things for each other. Both are tasks of one
/// executor.
#[derive(Default)]
pub struct Table<P: Places> {
    places: P,
    thing: RefCell<Thing<P>>,
    keeper: WakerSlot,
}

#[derive(Default)]
enum Thing<P: Places> {
    #[default]
    Nothing,
    /// The one who has the files took what was there, and the screens wait for what comes of it.
    Taken,
    /// For the screens. Whatever else was there means nothing any more.
    Gone,
    Came {
        card: u32,
        arrows: P::Place<Arrows>,
        dolphin: Result<Option<Dolphin>, Error>,
    },
    /// All its rows, as the file has them. The error can be of a change that the card did not take.
    List {
        list: List,
        rows: P::Place<Favorites>,
        trouble: Option<Error>,
    },
    Done(Task),
    Failed(Task, Error),
    /// For the one who has the files.
    ToDo(Work<P>),
}

enum Work<P: Places> {
    Edit(List, P::Place<Edit>),
    Arrows(P::Place<Arrows>),
    Dolphin([u8; Dolphin::SIZE]),
}

/// The same without what it is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    Edit(List),
    Arrows,
    Dolphin,
}

/// Something to do with the files. None of it is needed without a card, so where the flash is small the code for it is on
/// the card too: whoever does one says where that comes from, and nothing that is always there leads to
/// [`Errand::run`].
pub enum Errand<'e> {
    /// What the other firmware left is where it is looked for now, and the arrows and the dolphin come here.
    Brings {
        arrows: &'e mut Arrows,
        dolphin: &'e mut Option<Dolphin>,
    },
    /// The rows of this list do.
    Lists(List, &'e mut Favorites),
    /// This change to the list goes to the card.
    Edits(List, &'e Edit),
    Arrows(&'e Arrows),
    Dolphin(&'e [u8; Dolphin::SIZE]),
    /// The report of a crash, under the date of the start that told it.
    Crash(&'e Record, Stamp),
}

impl<P: Places> Thing<P> {
    #[inline(never)] // What was there has to be dropped, and many leave something.
    fn becomes(&mut self, other: Self) {
        *self = other;
    }
}

impl<P: Places> Table<P> {
    pub const fn new(places: P) -> Self {
        Self { places, thing: RefCell::new(Thing::Nothing), keeper: WakerSlot::new() }
    }

    /// Does all that has to do with files, for as long as the device is on.
    ///
    /// `next` waits until another card can be read, or none any more, and gives its serial number. A card that comes back
    /// counts as another one. It may be dropped while it waits. `does` does one [`Errand`], and `also` what else is to be
    /// done with each card, once the screens have theirs.
    pub async fn keep(
        &self,
        mut next: impl AsyncFnMut() -> Option<u32>,
        does: impl AsyncFn(Errand<'_>) -> Result<(), Error>,
        also: impl AsyncFn(),
    ) -> Infallible {
        let mut card = None;
        loop {
            // The card is asked for first, so nothing that was begun with one goes on with another.
            match select(next(), self.with(card, &does, &also)).await {
                Either::First(other) => card = other,
                Either::Second(never) => match never {},
            }
            self.leave(Thing::Gone);
        }
    }

    async fn with(
        &self,
        card: Option<u32>,
        does: &impl AsyncFn(Errand<'_>) -> Result<(), Error>,
        also: &impl AsyncFn(),
    ) -> Infallible {
        let Some(card) = card else { pending().await };
        self.is_clear().await;
        let (mut arrows, mut dolphin) = (self.place(Arrows::default).await, None);
        let brought = does(Errand::Brings { arrows: &mut arrows, dolphin: &mut dolphin }).await;
        self.leave(Thing::Came { card, arrows, dolphin: brought.map(|()| dolphin) });
        for list in [List::Favorites, List::Menu] {
            self.is_clear().await;
            self.lists(list, None, does).await;
        }
        also().await;
        loop {
            let work = self.order().await;
            let (task, errand) = match &work {
                Work::Edit(list, edit) => (Task::Edit(*list), Errand::Edits(*list, edit)),
                Work::Arrows(arrows) => (Task::Arrows, Errand::Arrows(arrows)),
                Work::Dolphin(state) => (Task::Dolphin, Errand::Dolphin(state)),
            };
            let done = does(errand).await;
            // The paths are others after it, so the list is read again.
            let is_moved = matches!(&work, Work::Edit(_, edit) if matches!(**edit, Edit::Moved { .. }));
            drop(work);
            match task {
                Task::Edit(list) if is_moved || done.is_err() => self.lists(list, done.err(), does).await,
                _ => self.leave(done.map_or_else(|error| Thing::Failed(task, error), |()| Thing::Done(task))),
            }
        }
    }

    /// `lost` is why the card did not take a change to the list.
    async fn lists(&self, list: List, lost: Option<Error>, does: &impl AsyncFn(Errand<'_>) -> Result<(), Error>) {
        let mut rows = self.place(Favorites::default).await;
        let read = does(Errand::Lists(list, &mut rows)).await;
        match read {
            Ok(()) => rows.is_read(),
            Err(_) => rows.read_again(),
        }
        self.leave(Thing::List { list, rows, trouble: lost.or(read.err()) });
    }

    async fn place<T: Unpin>(&self, make: fn() -> T) -> P::Place<T> {
        loop {
            match self.places.place(make) {
                Some(place) => return place,
                None => self.places.wait().await,
            }
        }
    }

    /// For the screens.
    fn leave(&self, thing: Thing<P>) {
        self.thing.borrow_mut().becomes(thing);
    }

    /// The screens took what was there, and leave the table alone from now on.
    async fn is_clear(&self) {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let thing = &mut *self.thing.borrow_mut();
            if let Thing::Nothing = thing {
                *thing = Thing::Taken;
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    async fn order(&self) -> Work<P> {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let thing = &mut *self.thing.borrow_mut();
            match replace(thing, Thing::Taken) {
                Thing::ToDo(work) => Poll::Ready(work),
                other => {
                    *thing = other;
                    Poll::Pending
                }
            }
        })
        .await
    }
}

/// The side of the screens. Nothing here waits.
#[derive(Default)]
pub struct Home {
    /// All of the card came, and it takes what is new.
    is_ready: bool,
    /// The one that had the arrows and the dolphin of the device last. When it comes back it does not bring older ones.
    card: Option<u32>,
    arrows: Owed,
    dolphin: Owed,
}

/// Whether the card still has to get it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Owed {
    #[default]
    Nothing,
    New,
    Asked,
    /// It is tried again with the next change, or when the card comes back.
    Failed,
}

impl Owed {
    /// The first of them turns into the second.
    fn turns(&mut self, from: Self, to: Self) -> bool {
        let is_it = *self == from;
        if is_it {
            *self = to;
        }
        is_it
    }
}

impl Home {
    /// For each time that the screens look at the keys. It takes what came from the card, and gives it what the person
    /// changed. The error is of something that the card did not take: the lists are then as the card has them.
    #[inline(never)] // What it takes of the stack is free again before anything is drawn.
    pub fn look<P: Places>(&mut self, table: &Table<P>, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        if home.arrows.take_new() {
            self.arrows = Owed::New;
        }
        if home.dolphin.take_new() {
            self.dolphin = Owed::New;
        }
        let thing = &mut *table.thing.borrow_mut();
        let trouble = match thing {
            Thing::Taken | Thing::ToDo(_) => return None,
            Thing::Nothing => None,
            _ => {
                table.keeper.wake();
                let trouble = self.hear(thing, favorites, home);
                thing.becomes(Thing::Nothing);
                trouble
            }
        };
        if let Some(work) = self.ask(&table.places, favorites, home) {
            thing.becomes(Thing::ToDo(work));
            table.keeper.wake();
        }
        // That there is no card is said where the card is shown.
        trouble.filter(|error| !matches!(error, Error::Gone | Error::Changed))
    }

    fn hear<P: Places>(&mut self, thing: &mut Thing<P>, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        match thing {
            Thing::Nothing | Thing::Taken | Thing::ToDo(_) => None,
            Thing::Gone => {
                self.is_ready = false;
                favorites.forget();
                home.menu.forget();
                None
            }
            Thing::Came { card, arrows, dolphin } => {
                let is_same = self.card.replace(*card) == Some(*card);
                match dolphin {
                    Ok(dolphin) => {
                        self.came(arrows, dolphin.take(), is_same, home);
                        None
                    }
                    Err(error) => {
                        for owed in [&mut self.arrows, &mut self.dolphin] {
                            *owed = if *owed == Owed::Nothing { Owed::Nothing } else { Owed::Failed };
                        }
                        Some(*error)
                    }
                }
            }
            Thing::List { list, rows, trouble } => {
                // The menu is the last.
                self.is_ready |= *list == List::Menu;
                let place = match list {
                    List::Favorites => favorites,
                    List::Menu => &mut home.menu,
                };
                swap(place, &mut **rows);
                *trouble
            }
            Thing::Done(task) => {
                match task {
                    Task::Edit(List::Favorites) => favorites.is_done(),
                    Task::Edit(List::Menu) => home.menu.is_done(),
                    // Something new meanwhile is still to be written.
                    Task::Arrows => _ = self.arrows.turns(Owed::Asked, Owed::Nothing),
                    Task::Dolphin => _ = self.dolphin.turns(Owed::Asked, Owed::Nothing),
                }
                None
            }
            Thing::Failed(task, error) => {
                match task {
                    Task::Edit(_) => {}
                    Task::Arrows => _ = self.arrows.turns(Owed::Asked, Owed::Failed),
                    Task::Dolphin => _ = self.dolphin.turns(Owed::Asked, Owed::Failed),
                }
                Some(*error)
            }
        }
    }

    /// The card counts, except where the device has something that this same card did not get. A card without a dolphin
    /// gets that of the device.
    fn came(&mut self, arrows: &mut Arrows, dolphin: Option<Dolphin>, is_same: bool, home: &mut AtHome) {
        let is_newer_here = |owed| is_same && owed != Owed::Nothing;
        self.arrows = if is_newer_here(self.arrows) {
            Owed::New
        } else {
            swap(&mut home.arrows, arrows);
            Owed::Nothing
        };
        self.dolphin = match dolphin {
            Some(dolphin) if !is_newer_here(self.dolphin) => {
                home.dolphin = dolphin;
                Owed::Nothing
            }
            None if home.dolphin == Dolphin::default() => Owed::Nothing,
            _ => Owed::New,
        };
    }

    /// What the card is still to get. Without room for it, it is asked for again at the next look.
    fn ask<P: Places>(&mut self, places: &P, favorites: &Favorites, home: &AtHome) -> Option<Work<P>> {
        if !self.is_ready {
            return None;
        }
        for (list, rows) in [(List::Favorites, favorites), (List::Menu, &home.menu)] {
            if let Some(edit) = rows.next() {
                return Some(Work::Edit(list, places.place(|| edit.clone())?));
            }
        }
        if self.arrows == Owed::New {
            let arrows = places.place(|| home.arrows.clone())?;
            self.arrows = Owed::Asked;
            return Some(Work::Arrows(arrows));
        }
        self.dolphin.turns(Owed::New, Owed::Asked).then(|| Work::Dolphin(home.dolphin.write()))
    }
}
