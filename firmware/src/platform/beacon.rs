// SPDX-License-Identifier: GPL-3.0-only

//! The beacon by which the person finds this Flipper. They turned it on, on the device, and it goes on with every screen
//! closed, behind the lock and after a restart, until they turn it off.
//!
//! What goes out is not decided here. The keeper in `areas/find` knows the finder tag and has its file on the card, and
//! sends through the port in `ports/beacons.rs`. This keeps the last one in the store of the device, so after a restart it
//! goes out before a card is read, and also without one. Whose turn it is on the radio is with [`Roles`]: the beacon of an
//! app goes first, a phone or a remote has it beside, and while one role ends and another begins it is silent.

use core::{
    cell::RefCell,
    future::{pending, poll_fn},
};

use embassy_futures::select::select;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex as Raw;
use embassy_time::{Duration, Ticker};
use oxiflipper_bluetooth::Beacon;
use oxiflipper_card::{Listener, Seen};
use oxiflipper_ports::{Silent, Store};
use oxiflipper_second_core::{BeaconOf, LeftOn};

use crate::platform::roles::Roles;

/// The device has one, for as long as it is on.
pub struct Finder<'a> {
    roles: &'a Roles,
    store: &'a dyn Store,
    left_on: RefCell<LeftOn>,
}

impl<'a> Finder<'a> {
    /// Goes on with what the person left on.
    pub fn new(roles: &'a Roles, store: &'a dyn Store) -> Self {
        let left_on = LeftOn::read(store);
        roles.set_beacon(BeaconOf::Find, left_on.beacon());
        Self { roles, store, left_on: RefCell::new(left_on) }
    }

    /// Whether it comes back after a restart. Right after a start this says that it did, and the keeper and the shell have
    /// to know it before they do anything: the shell shows the mark.
    pub fn is_left_on(&self) -> bool {
        self.left_on.borrow().comes_back()
    }

    /// For the port.
    pub fn set(&self, beacon: Option<Beacon>) {
        self.left_on.borrow_mut().set(beacon);
        self.roles.set_beacon(BeaconOf::Find, beacon);
    }

    /// Whoever has the keeper calls this each time after it did something. `is_left_on` is the switch of the person, which
    /// is still on while the device turns off. It is off when a program has the beacon, because that one ends with a
    /// restart.
    pub fn keep(&self, is_left_on: bool) {
        if self.left_on.borrow_mut().keep(self.store, is_left_on).is_err() {
            defmt::warn!("there is no room to keep whether the beacon is on");
        }
    }

    /// Why nothing goes out, or would not.
    pub fn silent(&self) -> Option<Silent> {
        self.roles.silent(BeaconOf::Find)
    }

    /// The next answer of [`Finder::silent`] that is not `known`, for the screen that shows it.
    pub async fn silence(&self, known: Option<Silent>) -> Option<Silent> {
        poll_fn(|cx| self.roles.poll_silent(cx, BeaconOf::Find, known)).await
    }
}

/// When the keeper has to look again by itself: a card came, which can have the finder tag, or a minute is over. By then
/// the battery can be at another level, and it can be the turn of the next key.
pub struct Rounds {
    card: Option<Listener<'static, Raw>>,
    minutes: Ticker,
}

impl Rounds {
    /// Without a listener, a card is seen a minute later at most.
    pub fn new(card: Option<Listener<'static, Raw>>) -> Self {
        Self { card, minutes: Ticker::every(Duration::from_secs(60)) }
    }

    pub async fn next(&mut self) {
        let Self { card, minutes } = self;
        let has_come = async {
            let Some(card) = card else { return pending().await };
            while !matches!(card.next().await, Seen::Ready { .. }) {}
        };
        select(has_come, minutes.next()).await;
    }
}
