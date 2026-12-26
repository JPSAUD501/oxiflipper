// SPDX-License-Identifier: GPL-3.0-only

//! Keeps what has to outlive a restart, and is there without a card. The values are in [`table`].
//!
//! Nobody waits for the flash. A new value counts at once, from memory, and [`run`] writes it when it harms nobody: never
//! while something goes on whose time counts, and an erase, which stops this core for some 22 ms, only when no key was
//! pressed for a while. Whoever ends the device waits for [`Store::all_written`] first.

pub mod table;

use core::{
    cell::{Cell, RefCell},
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal, waitqueue::MultiWakerRegistration};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_kept::{self as kept, Moment, Next, Ticket, Unkept, Waiting};
use oxiflipper_ports as ports;
use oxiflipper_services::log::Level;

use crate::{
    flash::{Flash, KeptPages, KeptWriter},
    log,
    second_core::SecondCore,
};
use table::{ALL, HELD, Item};

/// It is made in a task, for tasks of the same executor.
pub struct Store {
    flash: &'static Flash,
    core: &'static SecondCore,
    waiting: RefCell<Waiting<'static, { ALL.len() }, HELD>>,
    last_key: Cell<Option<Instant>>,
    /// How many go on whose time counts.
    timed: Cell<u32>,
    /// How many wait until everything is written.
    awaited: Cell<u32>,
    clearing: Cell<Clearing>,
    /// For [`run`].
    changed: Signal<NoopRawMutex, ()>,
    /// Whoever waits until [`run`] is so far. When there are more, they look more often.
    onlookers: RefCell<MultiWakerRegistration<4>>,
}

/// Why a value that is there says nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unusable {
    /// It is damaged, or gone from a store that has other values.
    Lost,
    /// It is whole, and a later firmware wrote it in its own way.
    Foreign,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clearing {
    No,
    Asked,
    Failed,
}

/// Counts one more for as long as it is there.
#[must_use = "it counts only until it is dropped"]
pub struct Counted<'s> {
    count: &'s Cell<u32>,
    changed: &'s Signal<NoopRawMutex, ()>,
}

impl<'s> Counted<'s> {
    fn new(count: &'s Cell<u32>, changed: &'s Signal<NoopRawMutex, ()>) -> Self {
        count.update(|count| count + 1);
        changed.signal(());
        Self { count, changed }
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.count.update(|count| count - 1);
        self.changed.signal(());
    }
}

impl Store {
    pub const fn new(flash: &'static Flash, core: &'static SecondCore) -> Self {
        Self {
            flash,
            core,
            waiting: RefCell::new(Waiting::new()),
            last_key: Cell::new(None),
            timed: Cell::new(0),
            awaited: Cell::new(0),
            clearing: Cell::new(Clearing::No),
            changed: Signal::new(),
            onlookers: RefCell::new(MultiWakerRegistration::new()),
        }
    }

    /// Copies a value, and says how long it is. It needs neither the second core nor [`run`], so it is right for the
    /// start. One that is there and makes no sense is as if there was none, and the log says so.
    pub fn read(&self, item: &Item, into: &mut [u8]) -> Option<usize> {
        let mut length = 0;
        let is_whole = self.look(item, &mut |part| {
            if let Some(place) = into.get_mut(length..length + part.len()) {
                place.copy_from_slice(part);
            }
            length += part.len();
        });
        (is_whole && length <= into.len()).then_some(length)
    }

    /// As [`Store::read`], for whoever cannot take what is damaged for nothing, or for the one from before. It is right for
    /// a value that every store is given before all others.
    pub fn find(&self, item: &Item, into: &mut [u8]) -> Result<Option<usize>, Unusable> {
        if self.waiting.borrow().find(&item.key).is_none() {
            let store = kept::Store::open(&KeptPages);
            if store.is_damaged(&KeptPages, &item.key, item.version) {
                return Err(Unusable::Lost);
            }
            match store.find(&KeptPages, &item.key) {
                None if store.is_new() => return Ok(None),
                None => return Err(Unusable::Lost),
                Some(value) if value.version() != item.version || value.len() > into.len() => {
                    return Err(Unusable::Foreign);
                }
                Some(_) => {}
            }
        }
        self.read(item, into).map(Some).ok_or(Unusable::Lost)
    }

    /// Gives all of a value, in parts, and says whether there was one.
    fn look(&self, item: &Item, take: &mut dyn FnMut(&[u8])) -> bool {
        let name = item.key.name();
        if let Some((ticket, bytes)) = self.waiting.borrow().find(&item.key) {
            if ticket.length().is_some() {
                take(bytes);
            }
            return ticket.length().is_some();
        }
        let store = kept::Store::open(&KeptPages);
        let Some(value) = store.find(&KeptPages, &item.key) else { return false };
        if value.version() != item.version || value.len() > item.key.limit() {
            let (version, length) = (value.version(), value.len());
            log::say!(Level::Warning, "store", "{name} is of version {version} with {length} bytes, and is left out");
            return false;
        }
        let (mut from, mut part) = (0, [0; 64]);
        loop {
            match value.read(&KeptPages, from, &mut part) {
                Ok(0) => return true,
                Ok(count) => {
                    take(&part[..count]);
                    from += count;
                }
                Err(kept::Torn) => {
                    log::say!(Level::Error, "store", "{name} cannot be read");
                    return false;
                }
            }
        }
    }

    /// From now on this value counts. When it has no room, the one of before does.
    pub fn keep(&self, item: &Item, value: &[u8]) -> Result<(), Unkept> {
        let mut left = value;
        self.fill(item, &mut |room| {
            let (now, later) = left.split_at(room.len().min(left.len()));
            room[..now.len()].copy_from_slice(now);
            left = later;
            now.len()
        })
    }

    fn fill(&self, item: &Item, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        let result = self.waiting.borrow_mut().keep(item.key, item.version, fill);
        if let Err(why) = result {
            log::say!(Level::Error, "store", "{} is not kept: {why:?}", item.key.name());
        }
        self.changed.signal(());
        result
    }

    /// From now on there is no such value. Its bytes can stay in the flash until [`Store::clear`].
    pub fn forget(&self, item: &Item) -> Result<(), Unkept> {
        let result = self.waiting.borrow_mut().forget(item.key);
        self.changed.signal(());
        result
    }

    /// The person is at the keys, so nothing is erased for a moment.
    pub fn key_pressed(&self) {
        self.last_key.set(Some(Instant::now()));
    }

    /// Nothing is written or erased while this is there. What is written now stops after the page or the eight bytes that
    /// it is at, and begins again later.
    pub fn hold_still(&self) -> Counted<'_> {
        Counted::new(&self.timed, &self.changed)
    }

    /// Writes all that waits now, without a look at the keys, and says whether it is in the flash. What [`hold_still`]
    /// asks for still counts, so the jobs end first.
    ///
    /// [`hold_still`]: Self::hold_still
    pub async fn all_written(&self, limit: Duration) -> bool {
        self.waiting.borrow_mut().try_again();
        let _awaited = Counted::new(&self.awaited, &self.changed);
        self.until(limit, || self.waiting.borrow().is_over()).await && self.waiting.borrow().is_empty()
    }

    /// As [`Store::all_written`], for one value and whatever waits before it.
    pub async fn is_written(&self, item: &Item, limit: Duration) -> bool {
        let _awaited = Counted::new(&self.awaited, &self.changed);
        self.until(limit, || self.waiting.borrow().is_settled(&item.key)).await
            && self.waiting.borrow().find(&item.key).is_none()
    }

    /// Erases all of it, with every byte that was ever there and with what another firmware kept.
    pub async fn clear(&self, limit: Duration) -> bool {
        self.waiting.borrow_mut().clear();
        self.clearing.set(Clearing::Asked);
        self.changed.signal(());
        self.until(limit, || self.clearing.get() != Clearing::Asked).await && self.clearing.get() == Clearing::No
    }

    /// How many bytes there are for more, without what still waits to be written.
    pub async fn free(&self) -> usize {
        kept::Store::open(&KeptPages).free(&KeptPages).await
    }

    async fn until(&self, limit: Duration, is_over: impl Fn() -> bool) -> bool {
        let over = poll_fn(|cx| {
            if is_over() {
                return Poll::Ready(());
            }
            self.onlookers.borrow_mut().register(cx.waker());
            Poll::Pending
        });
        with_timeout(limit, over).await.is_ok()
    }

    fn moment(&self) -> Moment {
        Moment {
            now: Instant::now().as_millis(),
            last_key: self.last_key.get().map(|key| key.as_millis()),
            is_timed: self.timed.get() > 0,
            is_awaited: self.awaited.get() > 0,
        }
    }

    /// Goes on with it until something begins whose time counts. Then it is `None`, and what was begun is dropped, which
    /// `kept` allows at any moment.
    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let mut work = pin!(work);
        // It has a turn after everything that it writes, so there it sees that.
        poll_fn(|cx| if self.timed.get() > 0 { Poll::Ready(None) } else { work.as_mut().poll(cx).map(Some) }).await
    }

    async fn write(&self, there: &mut kept::Store, ticket: Ticket<'static>) -> Result<(), Unkept> {
        let writer = self.flash.take(self.core).await.map_err(|_| Unkept::NotWritten)?;
        let mut writer = KeptWriter(writer);
        match ticket.length() {
            Some(_) => there.keep(&mut writer, ticket.key(), ticket.version(), ticket.bytes(&self.waiting)).await,
            None => there.forget(&mut writer, ticket.key()).await,
        }
    }

    async fn erase(&self, there: &mut kept::Store) -> Clearing {
        let Ok(writer) = self.flash.take(self.core).await else { return Clearing::Failed };
        if there.clear(&mut KeptWriter(writer)).await.is_ok() { Clearing::No } else { Clearing::Failed }
    }
}

impl ports::Store for Store {
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8])) {
        if let Some(item) = ALL.iter().find(|item| item.key.name() == name) {
            self.look(item, text);
        }
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), ports::Unkept> {
        let item = ALL.iter().find(|item| item.key.name() == name).ok_or(ports::Unkept)?;
        self.fill(item, fill).map_err(|_| ports::Unkept)
    }
}

/// Writes what waits, one value after the other.
#[embassy_executor::task]
pub async fn run(store: &'static Store) -> ! {
    let mut there = kept::Store::open(&KeptPages);
    loop {
        // Something may have come to its end since the last time.
        store.onlookers.borrow_mut().wake();
        if store.clearing.get() == Clearing::Asked {
            match store.unless_timed(store.erase(&mut there)).await {
                Some(result) => store.clearing.set(result),
                None => store.changed.wait().await,
            }
            continue;
        }
        let next = store.waiting.borrow().next(store.moment(), |key| there.needs_erase::<KeptPages>(key));
        match next {
            Next::Write(ticket) => match store.unless_timed(store.write(&mut there, ticket)).await {
                Some(Ok(())) => store.waiting.borrow_mut().written(&ticket),
                None | Some(Err(Unkept::Changed)) => {}
                Some(Err(why)) => {
                    log::say!(Level::Error, "store", "{} is not written: {why:?}", ticket.key().name());
                    store.waiting.borrow_mut().refused(&ticket);
                }
            },
            Next::At(moment) => {
                select(store.changed.wait(), Timer::at(Instant::from_millis(moment))).await;
            }
            Next::Nothing => store.changed.wait().await,
        }
    }
}
