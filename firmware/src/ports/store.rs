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
use oxiflipper_choices::AFTER_RESET;
use oxiflipper_kept::{self as kept, First, Ticket, Unkept, Waiting};
use oxiflipper_ports as ports;
use oxiflipper_services::log::Level;
use oxiflipper_ui::{Erase, Erased, LockRecord};

use crate::{
    errand::errand,
    flash::{Flash, KeptPages, KeptWriter},
    log,
    second_core::SecondCore,
};
use table::{ALL, APP_SECRET, HELD, Item, LOCK, SETTINGS};

pub use kept::Unusable;

/// For how long no key was pressed when a page is erased. A starting point.
const QUIET: Duration = Duration::from_secs(2);

/// It is made in a task, for tasks of the same executor.
pub struct Store {
    flash: &'static Flash,
    core: &'static SecondCore,
    waiting: RefCell<Waiting<HELD>>,
    last_key: Cell<Option<Instant>>,
    /// How many go on whose time counts.
    timed: Cell<u32>,
    /// How many wait until everything is written.
    awaited: Cell<u32>,
    reset: Cell<Reset>,
    /// For [`run`].
    changed: Signal<NoopRawMutex, ()>,
    /// Whoever waits until [`run`] is so far. When there are more, they look more often.
    onlookers: RefCell<MultiWakerRegistration<4>>,
    /// For [`Store::still`].
    let_go: Signal<NoopRawMutex, ()>,
}

/// It is there, and nothing here can read it.
struct Lost;

/// All that is ever done to the pages.
#[derive(Clone, Copy)]
enum Work {
    /// Ends what a loss of power left open.
    Tidy,
    Write(Ticket),
    BeginAgain(Erased),
}

/// How a value is kept now.
pub enum Found {
    Nothing,
    /// A battery that comes out now changes it: it is not written yet, or it is on its way out.
    Waits,
    /// It is in the flash, also when this firmware makes no sense of it.
    Written,
}

/// How far it is with [`Store::reset`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reset {
    No,
    Asked(Erased),
    /// The device starts again now. Whoever still wants to keep something has it from before, so nothing is taken.
    Done,
    Failed,
}

/// Counts one more for as long as it is there.
#[must_use = "it counts only until it is dropped"]
pub struct Counted<'s> {
    count: &'s Cell<u32>,
    store: &'s Store,
}

impl<'s> Counted<'s> {
    fn new(count: &'s Cell<u32>, store: &'s Store) -> Self {
        count.update(|count| count + 1);
        store.changed.signal(());
        Self { count, store }
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.count.update(|count| count - 1);
        self.store.changed.signal(());
        self.store.let_go.signal(());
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
            reset: Cell::new(Reset::No),
            changed: Signal::new(),
            let_go: Signal::new(),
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

    /// The record of the lock. As [`Store::read`], but what is damaged is not taken for nothing, nor for the one from
    /// before. There is none only when nothing was ever kept, because every store begins with it.
    pub fn find_lock(&self, into: &mut [u8]) -> Result<Option<usize>, Unusable> {
        if self.waiting.borrow().show(LOCK.key.number).is_none() {
            let Some(store) = kept::Store::open(&KeptPages) else { return Ok(None) };
            store.insist(&KeptPages, LOCK.key, LOCK.version, into.len())?;
        }
        self.read(&LOCK, into).map(Some).ok_or(Unusable::Lost)
    }

    /// Whether something is in the flash that this firmware cannot read, as after an update from one that kept it in another
    /// way. It counts as if it was never there, and the next value takes its place.
    pub fn has_lost(&self) -> bool {
        ALL.iter().any(|item| self.take(item, &mut |_| {}).is_err())
    }

    /// Gives all of a value, in parts, and says whether there was one.
    fn look(&self, item: &Item, take: &mut dyn FnMut(&[u8])) -> bool {
        self.take(item, take).unwrap_or(false)
    }

    fn take(&self, item: &Item, take: &mut dyn FnMut(&[u8])) -> Result<bool, Lost> {
        if let Some(bytes) = self.waiting.borrow().show(item.key.number) {
            let value = bytes.split_first();
            value.into_iter().for_each(|(_, value)| take(value));
            return Ok(value.is_some());
        }
        let Some((store, value)) = there(item) else { return Ok(false) };
        let (version, length) = (value.version, value.length());
        let is_ours = (item.oldest..=item.version).contains(&version)
            && (version < item.version || length <= usize::from(item.key.limit));
        if is_ours && store.show(&KeptPages, value, take) {
            return Ok(true);
        }
        let name = item.name;
        log::say!(Level::Warning, "store", "{name}, version {version}, {length} bytes: unreadable, left out");
        Err(Lost)
    }

    /// For what may only be used once it cannot be lost anymore.
    pub fn look_for(&self, item: &Item) -> Found {
        if matches!(self.reset.get(), Reset::Asked(_)) || self.waiting.borrow().show(item.key.number).is_some() {
            return Found::Waits;
        }
        if there(item).is_some() { Found::Written } else { Found::Nothing }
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
        self.takes()?;
        let result = self.waiting.borrow_mut().keep(item.key, item.version, fill);
        if let Err(why) = result {
            log::say!(Level::Error, "store", "{} is not kept: {why:?}", item.name);
        }
        self.changed.signal(());
        result
    }

    fn takes(&self) -> Result<(), Unkept> {
        match self.reset.get() {
            Reset::No | Reset::Failed => Ok(()),
            Reset::Asked(_) | Reset::Done => Err(Unkept::NotWritten),
        }
    }

    /// From now on there is no such value. Its bytes can stay in the flash until [`Store::reset`].
    pub fn forget(&self, item: &Item) -> Result<(), Unkept> {
        self.takes()?;
        let result = self.waiting.borrow_mut().forget(item.key.number);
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
        Counted::new(&self.timed, self)
    }

    /// Writes all that waits now, without a look at the keys, and says whether it is in the flash. What [`hold_still`]
    /// asks for still counts, so the jobs end first.
    ///
    /// [`hold_still`]: Self::hold_still
    pub fn all_written(&self, limit: Duration) -> impl Future<Output = bool> {
        self.waiting.borrow_mut().try_again();
        self.written(None, limit)
    }

    /// As [`Store::all_written`], for one value and whatever waits before it.
    pub fn is_written(&self, item: &Item, limit: Duration) -> impl Future<Output = bool> {
        self.written(Some(item.key.number), limit)
    }

    async fn written(&self, number: Option<u8>, limit: Duration) -> bool {
        let _awaited = Counted::new(&self.awaited, self);
        // What the flash did not take waits on, and nobody tries it again.
        self.until(limit, &|| !self.waits(number, |ticket| !ticket.is_refused)).await && !self.waits(number, |_| true)
    }

    /// Erases all of it, with every byte that was ever there. A device that is open and says that it was deleted is what
    /// the next start finds, or everything as it was when the power went before that. After it nothing is kept until the
    /// device starts again.
    pub async fn reset(&self, erased: Erased, limit: Duration) -> bool {
        self.waiting.borrow_mut().clear();
        self.reset.set(Reset::Asked(erased));
        self.changed.signal(());
        self.until(limit, &|| !matches!(self.reset.get(), Reset::Asked(_))).await && self.reset.get() == Reset::Done
    }

    async fn until(&self, limit: Duration, is_over: &dyn Fn() -> bool) -> bool {
        let over = poll_fn(|cx| {
            if is_over() {
                return Poll::Ready(());
            }
            self.onlookers.borrow_mut().register(cx.waker());
            Poll::Pending
        });
        with_timeout(limit, over).await.is_ok()
    }

    /// Whether one of these waits, of this number when there is one.
    fn waits(&self, number: Option<u8>, is_one: fn(&Ticket) -> bool) -> bool {
        self.waiting
            .borrow()
            .each()
            .any(|ticket| is_one(&ticket) && number.is_none_or(|number| number == ticket.number))
    }

    /// When a page may be erased, as far as the keys count.
    fn quiet(&self, is_awaited: bool) -> Instant {
        let last_key = self.last_key.get().filter(|_| !is_awaited);
        last_key.map_or(Instant::MIN, |key| key + QUIET)
    }

    /// Until nothing goes on whose time counts, and no key was pressed for a while. When somebody waits for what comes
    /// after it, `is_awaited`, the keys do not matter. It is for the one other who writes the flash, and erases pages of
    /// their own.
    pub async fn still(&self, is_awaited: bool) {
        loop {
            let quiet = self.quiet(is_awaited);
            if self.timed.get() > 0 {
                self.let_go.wait().await;
            } else if Instant::now() < quiet {
                Timer::at(quiet).await;
            } else {
                return;
            }
        }
    }

    /// Goes on with it until something begins whose time counts. Then it is `None`, and what was begun is dropped, which
    /// `kept` allows at any moment.
    pub async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let mut work = pin!(work);
        // It has a turn after everything that it writes, so there it sees that.
        poll_fn(|cx| if self.timed.get() > 0 { Poll::Ready(None) } else { work.as_mut().poll(cx).map(Some) }).await
    }

    /// What to do now, or until when there is nothing, unless something changes.
    fn next(&self, there: Option<&kept::Store>) -> Result<Work, Instant> {
        if self.timed.get() > 0 {
            return Err(Instant::MAX);
        }
        if let Reset::Asked(erased) = self.reset.get() {
            return Ok(Work::BeginAgain(erased));
        }
        let (quiet, mut until) = (self.quiet(self.awaited.get() > 0), Instant::MAX);
        for ticket in self.waiting.borrow().each().filter(|ticket| !ticket.is_refused) {
            let needs_erase = there.is_none_or(|there| there.needs_erase(ticket.length.into()));
            if !needs_erase || Instant::now() >= quiet {
                return Ok(Work::Write(ticket));
            }
            until = quiet;
        }
        Err(until)
    }

    /// Without a result it was dropped, and comes again.
    fn ended(&self, work: Work, done: Option<Result<(), Unkept>>) {
        let Some(done) = done.filter(|done| *done != Err(Unkept::Changed)) else { return };
        let number = match work {
            Work::Tidy => 0,
            Work::BeginAgain(_) => {
                self.reset.set(if done.is_ok() { Reset::Done } else { Reset::Failed });
                0
            }
            Work::Write(ticket) => {
                self.waiting.borrow_mut().written(ticket, done.is_ok());
                ticket.number
            }
        };
        if let Err(why) = done {
            log::say!(Level::Error, "store", "{number} is not written: {why:?}");
        }
    }

    async fn work(&self, there: &mut Option<kept::Store>, work: Work) -> Result<(), Unkept> {
        let mut writer = self.flash.take(self.core).await.map_err(|_| Unkept::NotWritten)?;
        errand(|here| self.works(there, &mut KeptWriter { writer: &mut writer, here }, work)).await
    }

    fn works(&self, there: &mut Option<kept::Store>, pages: &mut KeptWriter<'_, '_>, work: Work) -> Result<(), Unkept> {
        /// With what a store begins.
        fn first<'v>(item: &Item, value: &'v [u8]) -> First<'v> {
            First { key: item.key, version: item.version, value }
        }
        let mut lock = LockRecord::default();
        let store = match there {
            Some(store) => store,
            None if matches!(work, Work::Tidy) => return Ok(()),
            // A store that is new begins with the lock of an open device, whoever keeps something first.
            None => there.insert(kept::Store::begin(pages, first(&LOCK, &lock.to_bytes()))?),
        };
        match work {
            Work::Tidy => Ok(store.tidy(pages)?),
            Work::BeginAgain(erased) => {
                lock.erase = Erase::Over(erased);
                // A card that still has the settings of another firmware does not bring them again.
                store.begin_again(pages, &[first(&LOCK, &lock.to_bytes()), first(&SETTINGS, AFTER_RESET)])
            }
            Work::Write(ticket) if ticket.length == 0 => store.forget(pages, ticket.number),
            Work::Write(ticket) => {
                let Some(item) = ALL.iter().find(|item| item.key.number == ticket.number) else { return Ok(()) };
                let source = |from: usize, into: &mut [u8]| self.waiting.borrow().read(ticket, from, into);
                store.keep(pages, item.key, ticket.length.into(), &source)
            }
        }
    }
}

/// What the flash has of it.
fn there(item: &Item) -> Option<(kept::Store, kept::Value)> {
    let store = kept::Store::open(&KeptPages)?;
    let value = store.find(&KeptPages, item.key.number)?;
    Some((store, value))
}

/// What an area may ask for by its name. The secret of the apps is for nobody but them.
fn named(name: &str) -> Option<&'static Item> {
    ALL.iter().find(|item| item.name == name && name != APP_SECRET.name)
}

/// What it says to who only wants to know whether to try again.
pub const fn when(why: Unkept) -> ports::Unkept {
    match why {
        Unkept::NoRoom => ports::Unkept::NotYet,
        Unkept::TooLong | Unkept::NotWritten | Unkept::Changed => ports::Unkept::Never,
    }
}

impl ports::Store for Store {
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8])) {
        if let Some(item) = named(name) {
            self.look(item, text);
        }
    }

    fn free(&self) -> usize {
        let there = kept::Store::open(&KeptPages);
        let waiting = self.waiting.borrow();
        let changes = waiting.each().map(|ticket| (ticket.number, ticket.length.into()));
        kept::Store::free(there.as_ref(), &KeptPages, changes)
    }

    fn is_failing(&self) -> bool {
        self.waits(None, |ticket| ticket.is_refused)
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), ports::Unkept> {
        let item = named(name).ok_or(ports::Unkept::Never)?;
        self.fill(item, fill).map_err(when)
    }
}

/// Writes what waits, one value after the other.
#[embassy_executor::task(name = "store", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(store: &'static Store) -> ! {
    let mut there = kept::Store::open(&KeptPages);
    let mut next = Ok(Work::Tidy);
    loop {
        match next {
            Ok(work) => {
                let done = store.unless_timed(store.work(&mut there, work)).await;
                store.ended(work, done);
            }
            Err(until) => _ = select(store.changed.wait(), Timer::at(until)).await,
        }
        // Something may have come to its end.
        store.onlookers.borrow_mut().wake();
        next = store.next(there.as_ref());
    }
}
