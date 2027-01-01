// SPDX-License-Identifier: GPL-3.0-only

//! Keeps the card and the screens the same. The screens have what the person chose in memory and never wait for the card.
//! One task has the files. Between the two is a [`Table`], with one thing on it at a time.

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
    future::{pending, poll_fn},
    mem::swap,
    ops::ControlFlow,
    task::Poll,
};

use embassy_futures::select::{Either, select};
use oxiflipper_ports::{Files, WakerSlot};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Arrow, Arrows, AtHome, Dolphin, Edit, Favorites, Target};

use crate::{
    Seldom,
    keep::{List, bring_each, each, has_old, keep_dolphin},
};

/// Where the one who has the files and the one who has the screens leave things for each other. Both are tasks of one
/// executor. What is large is put together here and stays here: each other place for it would take its RAM too.
#[derive(Default)]
pub struct Table {
    thing: RefCell<Thing>,
    /// The one who has the files is on it, and the screens leave it alone.
    is_busy: Cell<bool>,
    keeper: WakerSlot,
}

#[derive(Default)]
#[allow(clippy::large_enum_variant, reason = "there is one of these, and no heap")]
enum Thing {
    #[default]
    Nothing,
    /// For the screens. Whatever else was there means nothing any more.
    Gone,
    Came {
        card: u32,
        arrows: Arrows,
        dolphin: Result<Option<Dolphin>, Error>,
    },
    /// All its rows, as the file has them. The error can be of a change that the card did not take.
    List {
        list: List,
        rows: Favorites,
        trouble: Option<Error>,
    },
    Done(Task),
    Failed(Task, Error),
    /// For the one who has the files.
    ToDo(Work),
}

#[allow(clippy::large_enum_variant, reason = "it is only ever on the table")]
enum Work {
    Edit(List, Edit),
    Arrows(Arrows),
    Dolphin([u8; Dolphin::SIZE]),
}

/// The same without what is large, which stays on the table while it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    /// The paths are others after one that is `is_moved`, so the list is read again.
    Edit {
        list: List,
        is_moved: bool,
    },
    Arrows,
    Dolphin,
}

/// What is done with each card and after each thing that the dolphin did, so its code is always there.
#[derive(Clone, Copy)]
pub enum Often<'s> {
    /// Whether the card has something where an older version of the other firmware had it.
    HasOld,
    /// The arrows and the dolphin of the card come to the table.
    Brings(&'s Table),
    /// This list does. It gives whether the files have more rows than there is room for.
    Lists(&'s Table, List),
    /// The dolphin that is on the table goes to the card.
    Dolphin(&'s Table),
}

impl Often<'_> {
    pub async fn run(self, files: &mut Files<'_>) -> Result<bool, Error> {
        match self {
            Self::HasOld => has_old(files).await,
            Self::Brings(table) => {
                let brought = bring_each(files, |arrow, target| {
                    if let Thing::Came { arrows, .. } = &mut *table.thing.borrow_mut() {
                        arrows.bring(arrow, target);
                    }
                })
                .await?;
                if let Thing::Came { dolphin, .. } = &mut *table.thing.borrow_mut() {
                    *dolphin = Ok(brought);
                }
                Ok(false)
            }
            Self::Lists(table, list) => {
                each(files, list, |_, target| {
                    if let Thing::List { rows, .. } = &mut *table.thing.borrow_mut() {
                        rows.bring(&target);
                    }
                    ControlFlow::Continue(())
                })
                .await
            }
            Self::Dolphin(table) => {
                let Some(state) = table.dolphin() else { return Ok(false) };
                keep_dolphin(files, &state).await.map(|()| false)
            }
        }
    }
}

impl Table {
    /// Does all that has to do with files, for as long as the device is on.
    ///
    /// `next` waits until another card can be read, or none any more, and gives its serial number. A card that comes back
    /// counts as another one. It may be dropped while it waits. `often` and `seldom` do what they are given, as its `run`
    /// does: whoever has them says where that takes its memory and its code from. `also` is what else is to be done with
    /// each card, once the screens have theirs.
    pub async fn keep(
        &self,
        mut next: impl AsyncFnMut() -> Option<u32>,
        often: impl AsyncFn(Often<'_>) -> Result<bool, Error>,
        seldom: impl AsyncFn(Seldom<'_>) -> Result<(), Error>,
        also: impl AsyncFn(),
    ) -> Infallible {
        let mut card = None;
        loop {
            // The card is asked for first, so nothing that was begun with one goes on with another.
            match select(next(), self.with(card, &often, &seldom, &also)).await {
                Either::First(other) => card = other,
                Either::Second(never) => match never {},
            }
            self.is_gone();
        }
    }

    async fn with(
        &self,
        card: Option<u32>,
        often: &impl AsyncFn(Often<'_>) -> Result<bool, Error>,
        seldom: &impl AsyncFn(Seldom<'_>) -> Result<(), Error>,
        also: &impl AsyncFn(),
    ) -> Infallible {
        let Some(card) = card else { pending().await };
        self.is_taken().await;
        self.begin(card);
        let mut done = match often(Often::HasOld).await {
            Ok(true) => seldom(Seldom::MovesOld).await,
            looked => looked.map(drop),
        };
        if done.is_ok() {
            done = often(Often::Brings(self)).await.map(drop);
        }
        self.is_brought(done);
        for list in [List::Favorites, List::Menu] {
            self.is_taken().await;
            self.begin_list(list);
            self.is_listed(often(Often::Lists(self, list)).await, None);
        }
        also().await;
        loop {
            let task = self.order().await;
            let done = match task {
                Task::Edit { list, .. } => seldom(Seldom::Edits(self, list)).await,
                Task::Arrows => seldom(Seldom::Arrows(self)).await,
                Task::Dolphin => often(Often::Dolphin(self)).await.map(drop),
            };
            match task {
                Task::Edit { list, is_moved } if is_moved || done.is_err() => {
                    self.begin_list(list);
                    self.is_listed(often(Often::Lists(self, list)).await, done.err());
                }
                _ => self.is_over(task, done),
            }
        }
    }

    pub(crate) fn edit(&self) -> Option<Edit> {
        match &*self.thing.borrow() {
            Thing::ToDo(Work::Edit(_, change)) => Some(change.clone()),
            _ => None,
        }
    }

    pub(crate) fn arrow(&self, arrow: Arrow) -> Option<Target> {
        match &*self.thing.borrow() {
            Thing::ToDo(Work::Arrows(arrows)) => arrows.get(arrow).cloned(),
            _ => None,
        }
    }

    fn dolphin(&self) -> Option<[u8; Dolphin::SIZE]> {
        match &*self.thing.borrow() {
            Thing::ToDo(Work::Dolphin(state)) => Some(*state),
            _ => None,
        }
    }

    /// Begins to put together what the screens get when it is whole.
    #[inline(never)] // A thing takes 2 KB of the stack on its way to the table, and the card is read with those free again.
    fn begin(&self, card: u32) {
        self.is_busy.set(true);
        *self.thing.borrow_mut() = Thing::Came { card, arrows: Arrows::default(), dolphin: Ok(None) };
    }

    #[inline(never)] // As above.
    fn begin_list(&self, list: List) {
        self.is_busy.set(true);
        *self.thing.borrow_mut() = Thing::List { list, rows: Favorites::default(), trouble: None };
    }

    fn is_brought(&self, done: Result<(), Error>) {
        if let (Thing::Came { dolphin, .. }, Err(error)) = (&mut *self.thing.borrow_mut(), done) {
            *dolphin = Err(error);
        }
        self.is_busy.set(false);
    }

    /// `lost` is why the card did not take a change to it.
    fn is_listed(&self, read: Result<bool, Error>, lost: Option<Error>) {
        if let Thing::List { rows, trouble, .. } = &mut *self.thing.borrow_mut() {
            match read {
                Ok(is_cut) => {
                    if is_cut {
                        rows.is_longer();
                    }
                    rows.is_read();
                }
                Err(_) => rows.read_again(),
            }
            *trouble = lost.or(read.err());
        }
        self.is_busy.set(false);
    }

    #[inline(never)] // As above.
    fn is_gone(&self) {
        *self.thing.borrow_mut() = Thing::Gone;
        self.is_busy.set(false);
    }

    #[inline(never)] // As above.
    fn is_over(&self, task: Task, done: Result<(), Error>) {
        *self.thing.borrow_mut() = done.map_or_else(|error| Thing::Failed(task, error), |()| Thing::Done(task));
        self.is_busy.set(false);
    }

    /// The screens took what was there.
    async fn is_taken(&self) {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            if matches!(*self.thing.borrow(), Thing::Nothing) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    async fn order(&self) -> Task {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let Thing::ToDo(work) = &*self.thing.borrow() else { return Poll::Pending };
            self.is_busy.set(true);
            Poll::Ready(match work {
                Work::Edit(list, edit) => Task::Edit { list: *list, is_moved: matches!(edit, Edit::Moved { .. }) },
                Work::Arrows(_) => Task::Arrows,
                Work::Dolphin(_) => Task::Dolphin,
            })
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
    pub fn look(&mut self, table: &Table, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        if home.arrows.take_new() {
            self.arrows = Owed::New;
        }
        if home.dolphin.take_new() {
            self.dolphin = Owed::New;
        }
        if table.is_busy.get() {
            return None;
        }
        let mut thing = table.thing.borrow_mut();
        let trouble = match &mut *thing {
            Thing::ToDo(_) => return None,
            Thing::Nothing => None,
            other => {
                let trouble = self.hear(other, favorites, home);
                *other = Thing::Nothing;
                table.keeper.wake();
                trouble
            }
        };
        if self.ask(&mut thing, favorites, home) {
            table.keeper.wake();
        }
        // That there is no card is said where the card is shown.
        trouble.filter(|error| !matches!(error, Error::Gone | Error::Changed))
    }

    #[inline(never)] // As above.
    fn hear(&mut self, thing: &mut Thing, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        match thing {
            Thing::Nothing | Thing::ToDo(_) => None,
            Thing::Gone => {
                self.is_ready = false;
                favorites.forget();
                home.menu.forget();
                None
            }
            Thing::Came { card, arrows, dolphin } => {
                let is_same = self.card.replace(*card) == Some(*card);
                match *dolphin {
                    Ok(dolphin) => {
                        self.came(arrows, dolphin, is_same, home);
                        None
                    }
                    Err(error) => {
                        for owed in [&mut self.arrows, &mut self.dolphin] {
                            *owed = if *owed == Owed::Nothing { Owed::Nothing } else { Owed::Failed };
                        }
                        Some(error)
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
                swap(place, rows);
                *trouble
            }
            Thing::Done(task) => {
                match *task {
                    Task::Edit { list: List::Favorites, .. } => favorites.is_done(),
                    Task::Edit { list: List::Menu, .. } => home.menu.is_done(),
                    // Something new meanwhile is still to be written.
                    Task::Arrows => _ = self.arrows.turns(Owed::Asked, Owed::Nothing),
                    Task::Dolphin => _ = self.dolphin.turns(Owed::Asked, Owed::Nothing),
                }
                None
            }
            Thing::Failed(task, error) => {
                match task {
                    Task::Edit { .. } => {}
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

    /// Puts what the card is still to get on the table. It says whether there was anything.
    #[inline(never)] // As above.
    fn ask(&mut self, thing: &mut Thing, favorites: &Favorites, home: &AtHome) -> bool {
        if !self.is_ready {
            return false;
        }
        for (list, rows) in [(List::Favorites, favorites), (List::Menu, &home.menu)] {
            if let Some(edit) = rows.next() {
                *thing = Thing::ToDo(Work::Edit(list, edit.clone()));
                return true;
            }
        }
        if self.arrows.turns(Owed::New, Owed::Asked) {
            *thing = Thing::ToDo(Work::Arrows(home.arrows.clone()));
        } else if self.dolphin.turns(Owed::New, Owed::Asked) {
            *thing = Thing::ToDo(Work::Dolphin(home.dolphin.write()));
        } else {
            return false;
        }
        true
    }
}
