// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    task::{Context, Poll},
};

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use oxiflipper_operations::Offers;
use oxiflipper_packages::Weighed;
use oxiflipper_ports::Permit;
use oxiflipper_updating::Reader;

/// The package that a command wants to install, for the person. The command waits for the answer.
pub struct Offer {
    shown: RefCell<Option<Weighed>>,
    /// How the person reads who said yes, for the updater. None is a no.
    answer: Signal<NoopRawMutex, Option<Reader>>,
}

impl Offer {
    pub const fn new() -> Self {
        Self { shown: RefCell::new(None), answer: Signal::new() }
    }

    /// Whether the person is asked about a package now.
    pub fn is_shown(&self) -> bool {
        self.shown.borrow().is_some()
    }

    /// The package that they are asked about. What speaks against it has to be read to them before their yes counts.
    #[allow(dead_code, reason = "the screen that asks comes with the shell")]
    pub fn look<T>(&self, look: impl FnOnce(&Weighed) -> T) -> Option<T> {
        self.shown.borrow().as_ref().map(look)
    }

    /// The person wants it, which only what comes from a key of theirs shows.
    pub fn agree(&self, _yes: &dyn Permit, reader: Reader) {
        if self.is_shown() {
            self.answer.signal(Some(reader));
        }
    }

    pub fn refuse(&self) {
        if self.is_shown() {
            self.answer.signal(None);
        }
    }
}

impl Offers for Offer {
    fn show(&self, weighed: Option<&Weighed>) {
        self.answer.reset();
        *self.shown.borrow_mut() = weighed.cloned();
    }

    fn poll_answer(&self, cx: &mut Context<'_>) -> Poll<Option<Reader>> {
        self.answer.poll_wait(cx)
    }
}
