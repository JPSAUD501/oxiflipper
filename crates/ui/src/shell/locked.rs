// SPDX-License-Identifier: GPL-3.0-only

//! What the lock gives to whoever has the memory and the link: what is to be kept, what is to be erased, and whether it
//! is locked. What the person sees of it is in [`lock`](crate::lock).

use oxiflipper_design::Signal;

use super::Shell;
use crate::{
    app::App,
    area::Backdrop,
    lock::{Erase, Erased, LockRecord, Locked, Tries},
};

/// After it could not be kept, the same is not given out again for this long, in milliseconds. A flash that refuses it
/// now does so in a moment, too.
const PAUSE: u32 = 30_000;

/// What the shell knows of who keeps it.
#[derive(Default)]
pub(super) struct Keeper {
    /// As it was kept last.
    kept: LockRecord,
    /// When that last failed.
    failed: Option<u32>,
    erase: Erase,
    /// What [`Shell::lock_news`] said last.
    told: Option<bool>,
}

impl Keeper {
    /// Nothing else is written while everything goes, or it would be there again.
    pub const fn is_erasing(&self) -> bool {
        !matches!(self.erase, Erase::No)
    }
}

impl<A: App> Shell<A> {
    /// What is behind the words of the lock, when the person wants it there.
    pub(super) fn backdrop(&self) -> Option<&dyn Backdrop> {
        self.app.backdrop().filter(|_| self.settings.lock_shows.dolphin)
    }

    /// Whether that goes on now: while there is light, and the lock has nothing to ask. Where nothing is to move it only
    /// goes on until there is a picture.
    pub(super) fn moves_behind_the_lock(&self) -> bool {
        let shows = &self.settings.lock_shows;
        let is_in_sight = self.locked.as_ref().is_some_and(Locked::is_closed)
            && self.scene.is_none()
            && !self.guests.is_on()
            && self.is_awake();
        is_in_sight && shows.dolphin && (shows.motion || self.app.backdrop().is_none())
    }

    /// What was kept, when the device starts, and before [`Shell::start_up`] and [`Shell::ask_to_forget`]. Without a record
    /// it starts as a new device does.
    pub fn bring_back_lock(&mut self, record: LockRecord, now: u32) {
        self.settings.code = record.code;
        self.settings.tries = Tries::brought_back(record.wrong, now);
        self.settings.was_locked = record.is_locked;
        self.keeper = Keeper { kept: record, erase: record.erase, ..Keeper::default() };
    }

    /// What is to be written down now, if anything is. Whoever keeps it asks after every key and every tick, and before the
    /// power goes, and says to [`Shell::lock_is_kept`] how it went. Until then no wrong passcode is said to be one.
    pub fn lock_to_keep(&self) -> Option<LockRecord> {
        let record = self.lock_record();
        let is_checking = self.settings.tries.is_checking();
        let may_try = is_checking || self.keeper.failed.is_none_or(|then| self.now.wrapping_sub(then) >= PAUSE);
        (may_try && (is_checking || record != self.keeper.kept)).then_some(record)
    }

    /// Whether this is now where a restart finds it.
    pub fn lock_is_kept(&mut self, record: &LockRecord, is_kept: bool) {
        self.keeper.failed = (!is_kept).then_some(self.now);
        if is_kept {
            self.keeper.kept = *record;
        }
        if *record != self.lock_record() {
            // Something else happened meanwhile, and that is given out next.
            return;
        }
        self.is_stale = true;
        if self.settings.tries.is_checking() {
            self.settings.tries.was_counted(is_kept);
            self.say_once(Some(Signal::Failed.pattern()));
            if let Some(locked) = &mut self.locked {
                locked.refuses();
            }
        }
        match record.erase {
            Erase::Going if is_kept && self.keeper.erase == Erase::No => self.begin_erasing(),
            Erase::Over(_) if self.is_showing_the_erasing() => {
                if is_kept {
                    // What is still in memory is of before. The device says what happened once it is as new.
                    self.starts_again = true;
                } else {
                    self.did_not_erase();
                }
            }
            _ => {}
        }
    }

    fn lock_record(&self) -> LockRecord {
        let settings = &self.settings;
        let is_last = settings.tries.is_last(settings.lock.erase_after_ten);
        let erase = if self.keeper.erase == Erase::No && is_last { Erase::Going } else { self.keeper.erase };
        LockRecord { code: settings.code, wrong: settings.tries.wrong(), is_locked: settings.was_locked, erase }
    }

    /// Whether the device is locked, once at the start and once at each change. This is the only place that the link hears
    /// it from.
    pub fn lock_news(&mut self) -> Option<bool> {
        let now = self.is_locked();
        (self.keeper.told.replace(now) != Some(now)).then_some(now)
    }

    /// Whether everything is to be deleted now: ten passcodes were wrong, the person chose that, and it is written down, so
    /// that a restart goes on with it. Whoever does it says how far it is with [`Shell::has_erased`] and how it ended with
    /// [`Shell::erase_is_over`]. The record of the lock is the one thing that is left alone: the last one takes its place,
    /// and without it a cut would open a device that is half erased.
    pub fn is_erasing(&self) -> bool {
        self.keeper.erase == Erase::Going && self.is_showing_the_erasing()
    }

    fn is_showing_the_erasing(&self) -> bool {
        self.locked.as_ref().is_some_and(Locked::is_erasing)
    }

    /// From 0 to 100.
    pub fn has_erased(&mut self, percent: u8) {
        if self.is_erasing()
            && let Some(locked) = &mut self.locked
        {
            locked.erases(percent);
            // It does not look as if it was off, because it has to stay on.
            (self.lit, self.is_stale) = (Some(self.now), true);
        }
    }

    /// How it ended. Once that is kept, [`Shell::starts_again`] says so. With `None` it could not go to its end: the device
    /// stays locked, and the person or a restart begins it again.
    pub fn erase_is_over(&mut self, erased: Option<Erased>) {
        if !self.is_erasing() {
            return;
        }
        let Some(erased) = erased else { return self.did_not_erase() };
        (self.settings.code, self.settings.was_locked) = (None, false);
        self.settings.tries = Tries::brought_back(0, self.now);
        (self.keeper.erase, self.keeper.failed) = (Erase::Over(erased), None);
    }

    fn did_not_erase(&mut self) {
        self.keeper.erase = Erase::Going;
        if let Some(locked) = &mut self.locked {
            locked.did_not_erase();
        }
        (self.lit, self.is_stale) = (Some(self.now), true);
    }

    /// It also comes from the passcode that the settings ask for, on a device that is open.
    fn begin_erasing(&mut self) {
        self.keeper.erase = Erase::Going;
        if self.locked.is_none() {
            self.guests.lock();
            self.quiet();
            self.cover(true);
        }
        self.show_the_erasing();
        self.settle();
    }

    /// What there is to see of it on the lock, also when the device starts.
    pub(super) fn show_the_erasing(&mut self) {
        let Some(locked) = &mut self.locked else { return };
        self.changed = self.now;
        match self.keeper.erase {
            Erase::No => {}
            Erase::Going => locked.erases(0),
            Erase::Over(erased) => {
                locked.has_erased(erased);
                // Nobody is glad of it, and whoever comes back to the device has to know.
                let pattern = Signal::Attention.pattern();
                (self.saying, self.started) = (Some((pattern, self.now)), Some(pattern));
            }
        }
    }

    /// The person read what was erased.
    pub(super) fn has_read_the_erasing(&mut self) {
        self.keeper.erase = Erase::No;
        self.uncover();
        self.settle();
    }
}
