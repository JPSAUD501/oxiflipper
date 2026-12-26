// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    task::{Context, Poll},
};

use embassy_sync::blocking_mutex::CriticalSectionMutex;
use oxiflipper_header::State;
use oxiflipper_ports::{Fault, Power, Supply};
use oxiflipper_services::log::Level;

use crate::{
    header::five_volts::{self, Feed, fault},
    log,
    shared::{self, Shared},
    turns::Turn,
};

/// Off for as long as somebody has them. The next job may be the one that turns them on again.
static LOW_RAIL: CriticalSectionMutex<RefCell<Option<Turn<'static, shared::Supply>>>> =
    CriticalSectionMutex::new(RefCell::new(None));

/// The power of the header, for who works for the person or for a guest, such as an app. What the person turned on stays
/// on whatever they do next, and what a guest turned on goes with it.
pub struct Given {
    shared: &'static Shared,
    is_guest: bool,
    /// What keeps the 5 V on: until they are there, and for a guest also after that.
    feed: RefCell<Asked>,
    turned_off: bool,
}

enum Asked {
    Nothing,
    /// They are on their way. Whoever asked can stop waiting, and then the next question of any kind ends this.
    Comes(Feed),
    Has {
        _feed: Feed,
    },
}

impl Given {
    pub const fn to_person(shared: &'static Shared) -> Self {
        Self::new(shared, false)
    }

    pub const fn to_guest(shared: &'static Shared) -> Self {
        Self::new(shared, true)
    }

    const fn new(shared: &'static Shared, is_guest: bool) -> Self {
        Self { shared, is_guest, feed: RefCell::new(Asked::Nothing), turned_off: false }
    }

    fn stop_waiting(&self) {
        let feed = &mut *self.feed.borrow_mut();
        if let Asked::Comes(_) = feed {
            *feed = Asked::Nothing;
        }
    }
}

impl Power for Given {
    fn supply(&self) -> Supply {
        self.stop_waiting();
        match five_volts::supply() {
            State::Off if five_volts::is_coming() => Supply::Comes,
            State::Off => Supply::Off,
            State::FromCable | State::FromBattery => Supply::On,
            State::Failed(why) => Supply::Failed(fault(why)),
        }
    }

    fn poll_on(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Fault>> {
        let asked = self.feed.get_mut();
        let feed = match core::mem::replace(asked, Asked::Nothing) {
            Asked::Comes(feed) => feed,
            // One that it has can be from before a fault.
            Asked::Nothing | Asked::Has { .. } => Feed::new(),
        };
        if feed.is_there(Some(cx.waker())) {
            if self.is_guest {
                *asked = Asked::Has { _feed: feed };
            } else {
                five_volts::switch(true);
            }
            return Poll::Ready(Ok(()));
        }
        if let State::Failed(why) = five_volts::state() {
            return Poll::Ready(Err(fault(why)));
        }
        *asked = Asked::Comes(feed);
        Poll::Pending
    }

    fn turn_off(&mut self) {
        *self.feed.get_mut() = Asked::Nothing;
        if !self.is_guest {
            five_volts::switch(false);
        }
    }

    fn poll_volts(&mut self, _: &mut Context<'_>) -> Poll<Option<u16>> {
        self.stop_waiting();
        Poll::Ready(five_volts::millivolts().map(|millivolts| millivolts / 10))
    }

    /// Who needs them has the turn with them. So has the card for a moment, while it is the one that turns them off.
    fn needs_low_rail(&self) -> bool {
        self.stop_waiting();
        LOW_RAIL.lock(|rail| rail.borrow().is_none()) && self.shared.supply.try_take().is_none()
    }

    fn set_low_rail(&mut self, is_on: bool) -> bool {
        self.stop_waiting();
        LOW_RAIL.lock(|rail| {
            let rail = &mut *rail.borrow_mut();
            if is_on {
                *rail = None;
                return true;
            }
            if rail.is_none() {
                match self.shared.supply.try_take() {
                    Some(mut supply) => {
                        supply.0.set_low();
                        *rail = Some(supply);
                        self.turned_off = true;
                    }
                    None => log::say!(Level::Warning, "header", "somebody needs the 3.3 V, so they stay on"),
                }
            }
            rail.is_some()
        })
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        if self.is_guest && self.turned_off {
            LOW_RAIL.lock(|rail| *rail.borrow_mut() = None);
        }
    }
}
