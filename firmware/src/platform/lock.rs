// SPDX-License-Identifier: GPL-3.0-only

//! What the lock has to find again after a restart, and the deleting of everything. What the person sees and what counts
//! as a try is in the shell. Here its record goes to the flash before anything is said of it.
//!
//! Whoever has the shell calls [`Lock::bring_back`] before `start_up`, and [`Lock::follow`] after every key and every
//! tick, and when [`Lock::has_news`]. So it is also called after the key that turns the device off, and what the store has
//! by then is written before the power goes.

use core::cell::Cell;

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::Duration;
use oxiflipper_ports::{
    Permit,
    machine::{Erase, Machine, Whole},
};
use oxiflipper_services::log::Level;
use oxiflipper_ui::{self as ui, App, LockRecord, Shell, Unreadable};
use oxiflipper_whole::Wiped;

use super::ending;
use crate::{
    calendar, log,
    ports::store::{Store, Unusable, table::LOCK},
};

/// The second core can hold the flash for three seconds. Until then the steps of the passcode stay on the display.
const PATIENCE: Duration = Duration::from_millis(3_500);

pub struct Lock {
    store: &'static Store,
    machine: &'static dyn Machine,
    record: Cell<Writing>,
    deleting: Cell<Deleting>,
    /// For [`run`].
    work: Signal<NoopRawMutex, ()>,
    /// For whoever has the shell.
    news: Signal<NoopRawMutex, ()>,
}

/// How far the last record is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writing {
    Rests,
    Waits(LockRecord),
    Over(LockRecord, bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deleting {
    No,
    /// So much of it is done, of 100.
    Goes(u8),
    Failed,
}

/// The person chose it for ten wrong passcodes, or on the lock that nothing else opens. The shell gives no other reason.
struct Chosen;
impl Permit for Chosen {}

impl Lock {
    pub const fn new(store: &'static Store, machine: &'static dyn Machine) -> Self {
        Self {
            store,
            machine,
            record: Cell::new(Writing::Rests),
            deleting: Cell::new(Deleting::No),
            work: Signal::new(),
            news: Signal::new(),
        }
    }

    /// Before `start_up`. When everything was deleted, the record says so and the lock tells it.
    ///
    /// What this gives is for the guest of the settings, once the device is open: the power went while the card was being
    /// emptied, and the rest is as it was. Nobody else hears of it, because [`ending::wiped`] is told only once.
    #[must_use = "the person has to hear that some of the card is gone"]
    pub fn bring_back<A: App>(&self, shell: &mut Shell<A>, now: u32) -> Option<Wiped> {
        let wiped = ending::wiped();
        let mut bytes = [0; LockRecord::SIZE];
        let found = match self.store.find_lock(&mut bytes) {
            // Nothing was ever kept here, so the shell gives its record at once.
            Ok(None) => return wiped,
            Ok(Some(length)) => {
                // The flash may not hold what was cut as it was written, and then this one is written once more.
                _ = self.store.keep(&LOCK, &bytes[..length]);
                LockRecord::from_bytes(&bytes[..length])
            }
            // It stays as it is, and a later firmware can still read it.
            Err(Unusable::Foreign) => Err(Unreadable),
            Err(Unusable::Lost) => {
                // One that says nothing cannot be read either. Without it, the one from before could be all that is left
                // when the store is tidied up, and that one may open the device.
                _ = self.store.keep(&LOCK, &[]);
                Err(Unreadable)
            }
        };
        if found.is_err() {
            log::say!(Level::Error, "lock", "its record cannot be read, so nothing opens it");
        }
        shell.bring_back_lock(found, now);
        match found.map_or(ui::Erase::No, |record| record.erase) {
            ui::Erase::No => wiped,
            // It goes on.
            ui::Erase::Going => None,
            // The person hears it now. What is kept with the date goes last, so the power can have gone before that.
            ui::Erase::Over(_) => {
                calendar::forget();
                None
            }
        }
    }

    /// Takes what the shell has to give, and tells it what came of the last time. It never waits. The answer is for the
    /// link: whether the device is locked, once at the start and once at each change.
    pub fn follow<A: App>(&self, shell: &mut Shell<A>) -> Option<bool> {
        if let Writing::Over(record, is_kept) = self.record.get() {
            self.record.set(Writing::Rests);
            shell.lock_is_kept(&record, is_kept);
        }
        if let Some(record) = shell.lock_to_keep() {
            if self.store.keep(&LOCK, &record.to_bytes()).is_ok() {
                self.record.set(Writing::Waits(record));
                self.work.signal(());
            } else {
                shell.lock_is_kept(&record, false);
            }
        }
        match self.deleting.get() {
            Deleting::No if shell.is_erasing() => {
                self.deleting.set(Deleting::Goes(0));
                self.work.signal(());
            }
            Deleting::No => {}
            Deleting::Goes(percent) => shell.has_erased(percent),
            Deleting::Failed => {
                self.deleting.set(Deleting::No);
                shell.did_not_erase();
            }
        }
        shell.lock_news()
    }

    /// Waits until [`Lock::follow`] has something to tell the shell.
    pub async fn has_news(&self) {
        self.news.wait().await;
    }

    /// The device starts again when it is over, so this only comes back when it could not be done.
    async fn delete(&self) {
        log::say!(Level::Warning, "lock", "everything is deleted now");
        let mut progress = |done: u32, total: u32| {
            let percent = (u64::from(done) * 100 / u64::from(total.max(1))).min(100) as u8;
            if self.deleting.replace(Deleting::Goes(percent)) != Deleting::Goes(percent) {
                self.news.signal(());
            }
        };
        let done = Whole::new(self.machine).erase(&Chosen, Erase::Everything, &mut progress).await;
        if let Err(why) = done {
            log::say!(Level::Error, "lock", "not everything is deleted: {why:?}");
        }
        self.deleting.set(Deleting::Failed);
        self.news.signal(());
    }
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(lock: &'static Lock) -> ! {
    loop {
        lock.work.wait().await;
        while let Writing::Waits(record) = lock.record.get() {
            let is_kept = lock.store.is_written(&LOCK, PATIENCE).await;
            // A newer one that came meanwhile has its own answer.
            if lock.record.get() == Writing::Waits(record) {
                lock.record.set(Writing::Over(record, is_kept));
                lock.news.signal(());
            }
        }
        if let Deleting::Goes(_) = lock.deleting.get() {
            lock.delete().await;
        }
    }
}
