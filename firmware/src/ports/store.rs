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
use oxiflipper_kept::{self as kept, First, Moment, Next, Ticket, Unkept, Waiting};
use oxiflipper_ports as ports;
use oxiflipper_services::log::Level;
use oxiflipper_ui::{Erase, Erased, LockRecord};

use crate::{
    flash::{Flash, KeptPages, KeptWriter},
    log,
    second_core::SecondCore,
};
use table::{ALL, APP_SECRET, HELD, Item, LOCK, SETTINGS};

pub use kept::Unusable;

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
        if self.waiting.borrow().find(&LOCK.key).is_none() {
            let Some(store) = kept::Store::open(&KeptPages) else { return Ok(None) };
            store.insist(&KeptPages, &LOCK.key, LOCK.version, into.len())?;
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
        let name = item.key.name();
        if let Some((ticket, bytes)) = self.waiting.borrow().find(&item.key) {
            if ticket.length().is_some() {
                take(bytes);
            }
            return Ok(ticket.length().is_some());
        }
        let store = kept::Store::open(&KeptPages);
        let Some(value) = store.as_ref().and_then(|store| store.find(&KeptPages, &item.key)) else { return Ok(false) };
        let is_ours = (item.oldest..=item.version).contains(&value.version());
        if !is_ours || value.version() == item.version && value.len() > item.key.limit() {
            let (version, length) = (value.version(), value.len());
            log::say!(Level::Warning, "store", "{name} is of version {version} with {length} bytes, and is left out");
            return Err(Lost);
        }
        let (mut from, mut part) = (0, [0; 64]);
        loop {
            match value.read(&KeptPages, from, &mut part) {
                Ok(0) => return Ok(true),
                Ok(count) => {
                    take(&part[..count]);
                    from += count;
                }
                Err(kept::Torn) => {
                    log::say!(Level::Error, "store", "{name} cannot be read");
                    return Err(Lost);
                }
            }
        }
    }

    /// For what may only be used once it cannot be lost anymore.
    pub fn look_for(&self, item: &Item) -> Found {
        if matches!(self.reset.get(), Reset::Asked(_)) || self.waiting.borrow().find(&item.key).is_some() {
            return Found::Waits;
        }
        let there = kept::Store::open(&KeptPages);
        let is_there = there.is_some_and(|there| there.find(&KeptPages, &item.key).is_some());
        if is_there { Found::Written } else { Found::Nothing }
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
            log::say!(Level::Error, "store", "{} is not kept: {why:?}", item.key.name());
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
        Counted::new(&self.timed, self)
    }

    /// Writes all that waits now, without a look at the keys, and says whether it is in the flash. What [`hold_still`]
    /// asks for still counts, so the jobs end first.
    ///
    /// [`hold_still`]: Self::hold_still
    pub async fn all_written(&self, limit: Duration) -> bool {
        self.waiting.borrow_mut().try_again();
        let _awaited = Counted::new(&self.awaited, self);
        self.until(limit, || self.waiting.borrow().is_over()).await && self.waiting.borrow().is_empty()
    }

    /// As [`Store::all_written`], for one value and whatever waits before it.
    pub async fn is_written(&self, item: &Item, limit: Duration) -> bool {
        let _awaited = Counted::new(&self.awaited, self);
        self.until(limit, || self.waiting.borrow().is_settled(&item.key)).await
            && self.waiting.borrow().find(&item.key).is_none()
    }

    /// Erases all of it, with every byte that was ever there. A device that is open and says that it was deleted is what
    /// the next start finds, or everything as it was when the power went before that. After it nothing is kept until the
    /// device starts again.
    pub async fn reset(&self, erased: Erased, limit: Duration) -> bool {
        self.waiting.borrow_mut().clear();
        self.reset.set(Reset::Asked(erased));
        self.changed.signal(());
        let is_over = || !matches!(self.reset.get(), Reset::Asked(_));
        self.until(limit, is_over).await && self.reset.get() == Reset::Done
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

    /// Until nothing goes on whose time counts, and no key was pressed for a while. When somebody waits for what comes
    /// after it, `is_awaited`, the keys do not matter. It is for the one other who writes the flash, and erases pages of
    /// their own.
    pub async fn still(&self, is_awaited: bool) {
        loop {
            let last_key = self.last_key.get().filter(|_| !is_awaited);
            let quiet = last_key.map_or(Instant::MIN, |key| key + Duration::from_millis(kept::QUIET));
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

    async fn write(&self, there: &mut Option<kept::Store>, ticket: Ticket<'static>) -> Result<(), Unkept> {
        let mut writer = self.writer().await?;
        let there = begun(there, &mut writer).await?;
        match ticket.length() {
            Some(_) => there.keep(&mut writer, ticket.key(), ticket.version(), ticket.bytes(&self.waiting)).await,
            None => there.forget(&mut writer, ticket.key()).await,
        }
    }

    async fn begin_again(&self, there: &mut Option<kept::Store>, erased: Erased) -> Result<(), Unkept> {
        let mut writer = self.writer().await?;
        let there = begun(there, &mut writer).await?;
        let record = LockRecord { erase: Erase::Over(erased), ..LockRecord::default() }.to_bytes();
        let lock = First { key: LOCK.key, version: LOCK.version, value: &record };
        // A card that still has the settings of another firmware does not bring them again.
        let settings = First { key: SETTINGS.key, version: SETTINGS.version, value: AFTER_RESET };
        there.begin_again(&mut writer, &[lock, settings]).await
    }

    /// Ends what a loss of power left open.
    async fn tidy(&self, there: &mut kept::Store) -> Result<(), Unkept> {
        Ok(there.tidy(&mut self.writer().await?).await?)
    }

    async fn writer(&self) -> Result<KeptWriter<'_>, Unkept> {
        self.flash.take(self.core).await.map(KeptWriter).map_err(|_| Unkept::NotWritten)
    }
}

/// A store that is new begins with the lock of an open device, whoever keeps something first.
async fn begun<'t>(
    there: &'t mut Option<kept::Store>,
    writer: &mut KeptWriter<'_>,
) -> Result<&'t mut kept::Store, Unkept> {
    match there {
        Some(there) => Ok(there),
        None => {
            let record = LockRecord::default().to_bytes();
            let lock = First { key: LOCK.key, version: LOCK.version, value: &record };
            Ok(there.insert(kept::Store::begin(writer, lock).await?))
        }
    }
}

/// What an area may ask for by its name. The secret of the apps is for nobody but them.
fn named(name: &str) -> Option<&'static Item> {
    ALL.iter().find(|item| item.key.name() == name && name != APP_SECRET.key.name())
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
        kept::Store::free(there.as_ref(), &KeptPages, self.waiting.borrow().each())
    }

    fn is_failing(&self) -> bool {
        self.waiting.borrow().is_failing()
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), ports::Unkept> {
        let item = named(name).ok_or(ports::Unkept::Never)?;
        self.fill(item, fill).map_err(when)
    }
}

/// Writes what waits, one value after the other.
#[embassy_executor::task(name = "store")]
pub async fn run(store: &'static Store) -> ! {
    let mut there = kept::Store::open(&KeptPages);
    if let Some(there) = &mut there
        && let Err(why) = store.tidy(there).await
    {
        log::say!(Level::Warning, "store", "something of before may be left: {why:?}");
    }
    loop {
        // Something may have come to its end since the last time.
        store.onlookers.borrow_mut().wake();
        if let Reset::Asked(erased) = store.reset.get() {
            match store.unless_timed(store.begin_again(&mut there, erased)).await {
                Some(Ok(())) => store.reset.set(Reset::Done),
                Some(Err(why)) => {
                    log::say!(Level::Error, "store", "it is not reset: {why:?}");
                    store.reset.set(Reset::Failed);
                }
                None => store.changed.wait().await,
            }
            continue;
        }
        let needs_erase = |key: &kept::Key<'_>| match &there {
            Some(there) => there.needs_erase::<KeptPages>(key),
            None => true,
        };
        let next = store.waiting.borrow().next(store.moment(), needs_erase);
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
