// SPDX-License-Identifier: GPL-3.0-only

//! Keeps the card and the screens the same. The screens have what the person chose in memory and never wait for the card.
//! One task has the files. Between the two is a [`Table`], with one thing on it at a time.

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
    future::{pending, poll_fn},
    mem::swap,
    ops::ControlFlow,
    pin::pin,
    task::Poll,
};

use embassy_futures::select::{Either, select};
use oxiflipper_ports::{Files, WakerSlot};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Arrow, Arrows, AtHome, Dolphin, Edit, Favorites, Target};

use crate::keep::{List, bring_each, each, edit, keep_dolphin, keep_each_arrow};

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

/// The same without what is large. The arrows stay on the table while they are written.
enum Order {
    Edit(List),
    Arrows,
    Dolphin([u8; Dolphin::SIZE]),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    Edit(List),
    Arrows,
    Dolphin,
}

/// Where a piece of work has its memory while it goes on. Together they need more than the table itself, and most of the time
/// none of them goes on.
pub trait Aside {
    /// It may have to wait for room first.
    fn within<T, F: Future<Output = T>>(&self, make: impl FnOnce() -> F) -> impl Future<Output = T>;
}

/// In the same place as whoever asks for it.
impl Aside for () {
    async fn within<T, F: Future<Output = T>>(&self, make: impl FnOnce() -> F) -> T {
        make().await
    }
}

impl Table {
    /// Does all that has to do with files, for as long as the device is on.
    ///
    /// `next` waits until another card can be read, or none any more, and gives its serial number. A card that comes back
    /// counts as another one. It may be dropped while it waits. `also` is what else is to be done with each card, once the
    /// screens have theirs.
    pub async fn keep(
        &self,
        files: &mut Files<'_>,
        aside: &impl Aside,
        mut next: impl AsyncFnMut() -> Option<u32>,
        mut also: impl AsyncFnMut(&mut Files<'_>),
    ) -> Infallible {
        let mut card = None;
        loop {
            // The card is asked for first, so nothing that was begun with one goes on with another.
            match select(next(), self.with(card, files, aside, &mut also)).await {
                Either::First(other) => card = other,
                Either::Second(never) => match never {},
            }
            self.is_gone();
        }
    }

    async fn with(
        &self,
        card: Option<u32>,
        files: &mut Files<'_>,
        aside: &impl Aside,
        also: &mut impl AsyncFnMut(&mut Files<'_>),
    ) -> Infallible {
        let Some(card) = card else { pending().await };
        // First of all, because it moves what older versions had elsewhere.
        self.is_taken().await;
        self.begin(card);
        let put = |arrow, target| {
            if let Thing::Came { arrows, .. } = &mut *self.thing.borrow_mut() {
                arrows.bring(arrow, target);
            }
        };
        let brought = aside.within(|| bring_each(files, put)).await;
        if let Thing::Came { dolphin, .. } = &mut *self.thing.borrow_mut() {
            *dolphin = brought;
        }
        self.is_busy.set(false);
        for list in [List::Favorites, List::Menu] {
            self.is_taken().await;
            aside.within(|| self.fill(files, list, None)).await;
        }
        aside.within(|| also(files)).await;
        loop {
            match self.order().await {
                Order::Edit(list) => {
                    let Some(change) = self.edit() else { continue };
                    let done = aside.within(|| edit(files, list, &change)).await;
                    if done.is_ok() && !matches!(change, Edit::Moved { .. }) {
                        self.is_over(Task::Edit(list), done);
                    } else {
                        aside.within(|| self.fill(files, list, done.err())).await;
                    }
                }
                Order::Arrows => {
                    let done = aside.within(|| keep_each_arrow(files, |arrow| self.arrow(arrow))).await;
                    self.is_over(Task::Arrows, done);
                }
                Order::Dolphin(state) => {
                    let done = aside.within(|| keep_dolphin(files, &state)).await;
                    self.is_over(Task::Dolphin, done);
                }
            }
        }
    }

    /// Reads a list for the screens.
    async fn fill(&self, files: &mut Files<'_>, list: List, lost: Option<Error>) {
        self.begin_list(list);
        // Pinned, it is made where it stays. Without that it goes there over the stack.
        let read = pin!(each(files, list, |_, target| {
            if let Thing::List { rows, .. } = &mut *self.thing.borrow_mut() {
                rows.bring(&target);
            }
            ControlFlow::Continue(())
        }))
        .await;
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

    /// It has to leave the table, because the list may be read into its place.
    #[inline(never)] // Or it is there more than once on the way.
    fn edit(&self) -> Option<Edit> {
        match &*self.thing.borrow() {
            Thing::ToDo(Work::Edit(_, change)) => Some(change.clone()),
            _ => None,
        }
    }

    fn arrow(&self, arrow: Arrow) -> Option<Target> {
        match &*self.thing.borrow() {
            Thing::ToDo(Work::Arrows(arrows)) => arrows.get(arrow).cloned(),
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

    async fn order(&self) -> Order {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let Thing::ToDo(work) = &*self.thing.borrow() else { return Poll::Pending };
            self.is_busy.set(true);
            Poll::Ready(match work {
                Work::Edit(list, _) => Order::Edit(*list),
                Work::Arrows(_) => Order::Arrows,
                Work::Dolphin(state) => Order::Dolphin(*state),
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
