// SPDX-License-Identifier: GPL-3.0-only

//! Keeps the card and the screens the same. The screens have what the person chose in memory and never wait for the card.
//! One task has the files. Between the two is a [`Table`], with one thing on it at a time.

use core::{
    cell::RefCell,
    convert::Infallible,
    future::{pending, poll_fn},
    ops::ControlFlow,
    task::Poll,
};

use embassy_futures::select::{Either, select};
use oxiflipper_ports::{Files, WakerSlot};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Arrows, AtHome, Dolphin, Edit, Favorites};

use crate::keep::{Brought, List, bring, each, edit, keep_arrows, keep_dolphin};

/// Where the one who has the files and the one who has the screens leave things for each other. Both are tasks of one
/// executor.
#[derive(Default)]
pub struct Table {
    thing: RefCell<Thing>,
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
        brought: Result<Brought, Error>,
    },
    /// All its rows, as the file has them.
    List(List, Result<Favorites, Error>),
    /// The card did not take a change, and these are the rows without it.
    NotDone(List, Result<Favorites, Error>, Error),
    Done(Task),
    Failed(Task, Error),
    /// For the one who has the files.
    ToDo(Work),
    /// It is on it.
    Taken,
}

#[allow(clippy::large_enum_variant, reason = "it only goes from one side to the other")]
enum Work {
    Edit(List, Edit),
    Arrows(Arrows),
    Dolphin([u8; Dolphin::SIZE]),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    Edit(List),
    Arrows,
    Dolphin,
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
        mut next: impl AsyncFnMut() -> Option<u32>,
        mut also: impl AsyncFnMut(&mut Files<'_>),
    ) -> Infallible {
        let mut card = None;
        loop {
            // The card is asked for first, so nothing that was begun with one goes on with another.
            match select(next(), self.with(card, files, &mut also)).await {
                Either::First(other) => card = other,
                Either::Second(never) => match never {},
            }
            self.thing.replace(Thing::Gone);
        }
    }

    async fn with(
        &self,
        card: Option<u32>,
        files: &mut Files<'_>,
        also: &mut impl AsyncFnMut(&mut Files<'_>),
    ) -> Infallible {
        let Some(card) = card else { pending().await };
        // First of all, because it moves what older versions had elsewhere.
        let brought = bring(files).await;
        self.put(Thing::Came { card, brought }).await;
        for list in [List::Favorites, List::Menu] {
            let rows = rows(files, list).await;
            self.put(Thing::List(list, rows)).await;
        }
        also(files).await;
        loop {
            let done = match self.take().await {
                Work::Edit(list, change) => match edit(files, list, &change).await {
                    Ok(()) if matches!(change, Edit::Moved { .. }) => Thing::List(list, rows(files, list).await),
                    Ok(()) => Thing::Done(Task::Edit(list)),
                    Err(error) => Thing::NotDone(list, rows(files, list).await, error),
                },
                Work::Arrows(arrows) => over(Task::Arrows, keep_arrows(files, &arrows).await),
                Work::Dolphin(state) => over(Task::Dolphin, keep_dolphin(files, &state).await),
            };
            self.thing.replace(done);
        }
    }

    /// Once the screens took what was there before.
    async fn put(&self, thing: Thing) {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            if matches!(*self.thing.borrow(), Thing::Nothing) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
        self.thing.replace(thing);
    }

    async fn take(&self) -> Work {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let mut thing = self.thing.borrow_mut();
            match core::mem::replace(&mut *thing, Thing::Taken) {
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

fn over(task: Task, done: Result<(), Error>) -> Thing {
    done.map_or_else(|error| Thing::Failed(task, error), |()| Thing::Done(task))
}

async fn rows(files: &mut Files<'_>, list: List) -> Result<Favorites, Error> {
    let mut rows = Favorites::default();
    each(files, list, |_, target| {
        rows.bring(&target);
        ControlFlow::Continue(())
    })
    .await?;
    rows.is_read();
    Ok(rows)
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
    pub fn look(&mut self, table: &Table, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        if home.arrows.take_new() {
            self.arrows = Owed::New;
        }
        if home.dolphin.take_new() {
            self.dolphin = Owed::New;
        }
        let mut thing = table.thing.borrow_mut();
        let trouble = match core::mem::take(&mut *thing) {
            busy @ (Thing::ToDo(_) | Thing::Taken) => {
                *thing = busy;
                return None;
            }
            Thing::Nothing => None,
            other => {
                table.keeper.wake();
                self.hear(other, favorites, home)
            }
        };
        if let Some(work) = self.work(favorites, home) {
            *thing = Thing::ToDo(work);
            table.keeper.wake();
        }
        // That there is no card is said where the card is shown.
        trouble.filter(|error| !matches!(error, Error::Gone | Error::Changed))
    }

    fn hear(&mut self, thing: Thing, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        let mut fill = |list, rows: Result<Favorites, Error>| {
            let place = match list {
                List::Favorites => &mut *favorites,
                List::Menu => &mut home.menu,
            };
            let trouble = rows.as_ref().err().copied();
            *place = rows.unwrap_or_default();
            trouble
        };
        match thing {
            Thing::Nothing | Thing::ToDo(_) | Thing::Taken => None,
            Thing::Gone => {
                self.is_ready = false;
                favorites.forget();
                home.menu.forget();
                None
            }
            Thing::Came { card, brought } => {
                let is_same = self.card.replace(card) == Some(card);
                match brought {
                    Ok(brought) => {
                        self.came(brought, is_same, home);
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
            Thing::List(list, rows) => {
                // The menu is the last.
                self.is_ready |= list == List::Menu;
                fill(list, rows)
            }
            Thing::NotDone(list, rows, error) => {
                fill(list, rows);
                Some(error)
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
                Some(error)
            }
        }
    }

    /// The card counts, except where the device has something that this same card did not get. A card without a dolphin
    /// gets that of the device.
    fn came(&mut self, brought: Brought, is_same: bool, home: &mut AtHome) {
        let is_newer_here = |owed| is_same && owed != Owed::Nothing;
        self.arrows = if is_newer_here(self.arrows) {
            Owed::New
        } else {
            home.arrows = brought.arrows;
            Owed::Nothing
        };
        self.dolphin = match brought.dolphin {
            Some(dolphin) if !is_newer_here(self.dolphin) => {
                home.dolphin = dolphin;
                Owed::Nothing
            }
            None if home.dolphin == Dolphin::default() => Owed::Nothing,
            _ => Owed::New,
        };
    }

    fn work(&mut self, favorites: &Favorites, home: &AtHome) -> Option<Work> {
        if !self.is_ready {
            return None;
        }
        let edit = |list, rows: &Favorites| rows.next().cloned().map(|edit| Work::Edit(list, edit));
        edit(List::Favorites, favorites)
            .or_else(|| edit(List::Menu, &home.menu))
            .or_else(|| self.arrows.turns(Owed::New, Owed::Asked).then(|| Work::Arrows(home.arrows.clone())))
            .or_else(|| self.dolphin.turns(Owed::New, Owed::Asked).then(|| Work::Dolphin(home.dolphin.write())))
    }
}
