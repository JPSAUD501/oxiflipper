// SPDX-License-Identifier: GPL-3.0-only

//! What the lock gives to whoever has the memory and the link: what is to be kept, what is to be erased, and whether it
//! is locked. What the person sees of it is in [`lock`](crate::lock).

use oxiflipper_design::{Cue, Signal};

use super::Shell;
use crate::{
    app::App,
    area::Backdrop,
    lock::{Code, Erase, LockRecord, Locked, Opens, Tries, Unreadable},
};

/// After it could not be kept, the same is not given out again for this long, in milliseconds. A flash that refuses it
/// now does so in a moment, too.
const PAUSE: u32 = 30_000;

/// What the shell knows of who keeps it.
#[derive(Default)]
pub(super) struct Keeper {
    /// As it was kept last. There is none on a new device, so it gets one at once.
    kept: Option<LockRecord>,
    /// It was given out, and nobody said yet how that went.
    given: Option<LockRecord>,
    /// What is kept cannot be read. It stays as it is until the person wants everything deleted: a firmware that can read
    /// it still opens the device.
    is_lost: bool,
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

    /// Whether the device starts locked, whatever the settings say.
    pub const fn stays_locked(&self) -> bool {
        self.is_lost || self.is_erasing()
    }

    pub fn opens(&self, code: Option<Code>) -> Opens {
        if self.is_lost { Opens::Nothing } else { code.map_or(Opens::Back, Opens::Code) }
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

    /// What was kept, when the device starts, and before [`Shell::start_up`] and [`Shell::ask_to_forget`]. One that cannot
    /// be read opens nothing. A device that never kept one does not come here, and starts as a new one.
    pub fn bring_back_lock(&mut self, found: Result<LockRecord, Unreadable>, now: u32) {
        let Ok(record) = found else {
            self.keeper = Keeper { is_lost: true, ..Keeper::default() };
            return;
        };
        self.settings.code = record.code;
        self.settings.tries = Tries::brought_back(record.wrong, now);
        self.settings.was_locked = record.is_locked;
        self.keeper = Keeper { kept: Some(record), erase: record.erase, ..Keeper::default() };
    }

    /// What is to be written down now, if anything is, and each only once. Whoever keeps it asks after every key and every
    /// tick, and before the power goes, and says to [`Shell::lock_is_kept`] how it went. Until then no wrong passcode is
    /// said to be one.
    pub fn lock_to_keep(&mut self) -> Option<LockRecord> {
        if self.keeper.is_lost && !self.keeper.is_erasing() {
            return None;
        }
        let record = self.lock_record();
        let is_checking = self.settings.tries.is_checking();
        let may_try = is_checking || self.keeper.failed.is_none_or(|then| self.now.wrapping_sub(then) >= PAUSE);
        let is_news = is_checking || self.keeper.kept != Some(record);
        (may_try && is_news && self.keeper.given.replace(record) != Some(record)).then_some(record)
    }

    /// Whether this is now where a restart finds it.
    pub fn lock_is_kept(&mut self, record: &LockRecord, is_kept: bool) {
        self.keeper.given.take_if(|given| given == record);
        self.keeper.failed = (!is_kept).then_some(self.now);
        if is_kept {
            self.keeper.kept = Some(*record);
        }
        if *record != self.lock_record() {
            // Something else happened meanwhile, and that is given out next.
            return;
        }
        self.is_stale = true;
        if self.settings.tries.is_checking() {
            self.settings.tries.was_counted(is_kept);
            self.cue(Cue::Wrong);
            if let Some(locked) = &mut self.locked {
                locked.refuses();
            }
        }
        match (record.erase, self.keeper.erase) {
            (Erase::Going, Erase::No) if is_kept => self.begin_erasing(),
            (Erase::Going, Erase::Going) if !is_kept => self.stops_erasing(),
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

    /// Whether everything is to be deleted now: ten passcodes were wrong and the person chose that, or nothing else opens
    /// the device and the person wants it. It is written down by then, so that a restart goes on with it.
    ///
    /// Whoever does it says how far it is with [`Shell::has_erased`], and starts the device again when all is gone. The
    /// record of the lock goes last, because without it a cut would open a device that is half erased. In its place comes
    /// one with [`Erase::Over`], and the lock says so until somebody read it, also after another start.
    pub fn is_erasing(&self) -> bool {
        self.keeper.kept.is_some_and(|kept| kept.erase == Erase::Going)
            && self.locked.as_ref().is_some_and(Locked::is_erasing)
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

    /// It could not go to its end. The device stays locked, and the person or a restart begins it again.
    pub fn did_not_erase(&mut self) {
        if self.is_erasing() {
            self.stops_erasing();
        }
    }

    fn stops_erasing(&mut self) {
        if let Some(locked) = &mut self.locked {
            locked.did_not_erase();
            (self.lit, self.is_stale) = (Some(self.now), true);
        }
    }

    /// It also comes from the passcode that the settings ask for, on a device that is open. What could not be written down
    /// before is tried again at once, because the person asks for it.
    pub(super) fn begin_erasing(&mut self) {
        (self.keeper.erase, self.keeper.failed) = (Erase::Going, None);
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
