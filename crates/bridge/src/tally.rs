// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, task::Waker};

use oxiflipper_ports::{Computer, Passed, WakerSlot};
use oxiflipper_usb::Raised;

/// What went through, what did not, and what the program at the computer does, until the job asks.
///
/// The computer says nothing of a program that opens the port. Most raise DTR or RTS for as long as they have it, but one
/// that starts a board by them leaves both low while it goes on talking. So a program is there while one of them is up, and
/// also from when it says or takes something.
pub struct Tally {
    all: Cell<Passed>,
    told: Cell<Passed>,
    lost: Cell<Lost>,
    is_open: Cell<bool>,
    /// How many packets found a place since the lines last changed.
    placed: Cell<u8>,
    speed: Cell<u32>,
    waker: WakerSlot,
}

/// In bytes, for each direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Lost {
    /// The adapter had them when it ended.
    pub to_pin: u32,
    /// They were damaged, or the computer did not take them in time.
    pub from_pin: u32,
}

/// So many packets wait in the hardware when nobody takes them.
const WAITING: u8 = 2;

impl Default for Tally {
    fn default() -> Self {
        Self::new()
    }
}

impl Tally {
    pub const fn new() -> Self {
        const NONE: Passed = Passed { to_pin: 0, from_pin: 0, lost: 0 };
        Self {
            all: Cell::new(NONE),
            told: Cell::new(NONE),
            lost: Cell::new(Lost { to_pin: 0, from_pin: 0 }),
            is_open: Cell::new(false),
            placed: Cell::new(0),
            speed: Cell::new(0),
            waker: WakerSlot::new(),
        }
    }

    /// Another adapter begins, and what the one before lost is no news any more.
    pub fn starts_over(&self) {
        self.all.take();
        self.told.take();
        self.lost.take();
    }

    /// What went through since the last time. When that is nothing, the waker hears of the next thing.
    pub fn passed(&self, waker: &Waker) -> Option<Passed> {
        self.waker.register(waker);
        let all = self.all.get();
        let told = self.told.replace(all);
        (all != told).then(|| Passed {
            to_pin: all.to_pin.wrapping_sub(told.to_pin),
            from_pin: all.from_pin.wrapping_sub(told.from_pin),
            lost: all.lost.wrapping_sub(told.lost),
        })
    }

    /// Since the adapter began.
    pub fn lost(&self) -> Lost {
        self.lost.get()
    }

    /// For as long as the computer sees the adapter.
    pub fn computer(&self) -> Computer {
        if self.is_open.get() { Computer::Open(self.speed.get()) } else { Computer::Closed }
    }

    pub(crate) fn raised(&self, Raised { is_ready, asks_to_send }: Raised) {
        self.is_open.set(is_ready || asks_to_send);
        self.placed.set(0);
        self.waker.wake();
    }

    pub(crate) fn asked_for(&self, speed: u32) {
        if self.speed.replace(speed) != speed {
            self.waker.wake();
        }
    }

    pub(crate) fn computer_spoke(&self) {
        self.is_open.set(true);
        self.waker.wake();
    }

    pub(crate) fn reached_pin(&self, count: u32) {
        self.count(|all| all.to_pin = all.to_pin.wrapping_add(count));
    }

    /// They found a place in the hardware. When more did than it has places, a program takes them.
    pub(crate) fn reached_computer(&self, count: u32) {
        let placed = self.placed.get().saturating_add(1);
        self.placed.set(placed);
        if placed > WAITING {
            self.is_open.set(true);
        }
        self.count(|all| all.from_pin = all.from_pin.wrapping_add(count));
    }

    pub(crate) fn lost_to_pin(&self, count: u32) {
        self.lose(Lost { to_pin: count, from_pin: 0 });
    }

    pub(crate) fn lost_from_pin(&self, count: u32) {
        self.lose(Lost { to_pin: 0, from_pin: count });
    }

    fn lose(&self, more: Lost) {
        let lost = self.lost.get();
        self.lost.set(Lost {
            to_pin: lost.to_pin.wrapping_add(more.to_pin),
            from_pin: lost.from_pin.wrapping_add(more.from_pin),
        });
        self.count(|all| all.lost = all.lost.wrapping_add(more.to_pin).wrapping_add(more.from_pin));
    }

    fn count(&self, count: impl FnOnce(&mut Passed)) {
        let mut all = self.all.get();
        count(&mut all);
        self.all.set(all);
        self.waker.wake();
    }
}
