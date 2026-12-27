// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::task::{Context, Poll, Waker};

use oxiflipper_ports as ports;
use oxiflipper_storage::Stamp;

/// A clock that stands still until somebody moves it.
#[derive(Clone)]
pub struct Clock(Rc<Inside>);

struct Now(AtomicU64);

impl ports::Ticks for Now {
    fn now(&self) -> u64 {
        self.0.load(Relaxed)
    }
}

struct Inside {
    now: Now,
    date: Cell<Stamp>,
    waiting: RefCell<Vec<(u64, Waker)>>,
}

impl Clock {
    pub(crate) fn new() -> Self {
        let date = Stamp { year: 2026, month: 12, day: 25, hour: 12, minute: 30, second: 0 };
        Self(Rc::new(Inside { now: Now(AtomicU64::new(0)), date: Cell::new(date), waiting: RefCell::default() }))
    }

    /// In milliseconds since the device started.
    pub fn time(&self) -> u64 {
        self.0.now.0.load(Relaxed)
    }

    /// The same time, for what may run in an interrupt.
    pub fn ticks(&self) -> &dyn ports::Ticks {
        &self.0.now
    }

    /// Moves it to a moment, and wakes who waits for that.
    ///
    /// # Panics
    ///
    /// When it would go back.
    pub fn set_time(&self, now: u64) {
        assert!(now >= self.time(), "time does not go back");
        self.0.now.0.store(now, Relaxed);
        let due: Vec<_> = self.0.waiting.borrow_mut().extract_if(.., |(moment, _)| *moment <= now).collect();
        due.into_iter().for_each(|(_, waker)| waker.wake());
    }

    /// The date does not follow the time by itself.
    pub fn set_date(&self, date: Stamp) {
        self.0.date.set(date);
    }

    /// The first moment that somebody waits for.
    pub fn next(&self) -> Option<u64> {
        self.0.waiting.borrow().iter().map(|(moment, _)| *moment).min()
    }
}

impl ports::Clock for Clock {
    fn now(&self) -> u64 {
        self.time()
    }

    fn date(&self) -> Stamp {
        self.0.date.get()
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if self.time() >= moment {
            return Poll::Ready(());
        }
        let mut waiting = self.0.waiting.borrow_mut();
        if !waiting.iter().any(|(other, waker)| *other == moment && waker.will_wake(cx.waker())) {
            waiting.push((moment, cx.waker().clone()));
        }
        Poll::Pending
    }
}
