// SPDX-License-Identifier: GPL-3.0-only

//! What whoever does the works and whoever loads the code take from the shell, and give back to it.

use oxiflipper_protocol::oxi::ProblemCode;

use super::{Does, Shell};
use crate::{
    app::{App, Change},
    loading::Loading,
    memory::Memory,
    seat::OnLine,
    system::{Registry, Seats, System},
    ticket::Ticket,
    work::{By, Order, Place},
};

/// How long what a key began to send still counts once its screen is there, in milliseconds. After that the person may
/// have put the device down, so they press again.
const COUNTS_FOR: u32 = 1000;

/// A key opened something whose code is on its way.
#[derive(Clone, Copy)]
pub(super) struct Awaited {
    by: By,
    does: Does,
    since: u32,
}

impl<A: App> Shell<A> {
    /// What waits for code from the card: the state "opening". Whoever loads it says how that went with
    /// [`Shell::arrived`].
    pub fn loading(&self) -> Option<&Loading> {
        self.app.loading()
    }

    /// The code that something waits for is there, or does not come and why. What was asked for goes on from there. A key
    /// that sends still does when that took no longer than a second, and one that changes something however long it took,
    /// when nobody pressed Back meanwhile.
    pub fn arrived(&mut self, how: Result<(), ProblemCode>) {
        let before = self.before();
        let key = self.awaited.take();
        let change = self.with(|app, device| app.arrived(how, device));
        if self.app.loading().is_some() {
            // It waits for another part now, or for the person to try again.
            self.awaited = key;
        }
        let by = key.map_or(By::Person, |key| key.by);
        let is_in_time = |key: &Awaited| !key.does.sends || self.now.wrapping_sub(key.since) <= COUNTS_FOR;
        let does = key.filter(is_in_time).map_or(Does::default(), |key| key.does);
        if self.is_covered() {
            return self.go_on_behind(change);
        }
        self.asked(by, &before, change);
        self.follow_touch(change, does.sends);
        if does.sends || does.commits {
            self.begin(does, change == Change::Sent, false, by);
        }
    }

    /// A touch may have asked for code that is not there yet.
    pub(super) fn awaits(&mut self, by: By, does: Does) {
        self.awaited = self.app.loading().map(|_| self.awaited.unwrap_or(Awaited { by, does, since: self.now }));
    }
}

impl<R: Registry + OnLine<0>, M: Memory> Shell<System<R, M>> {
    /// The same order, with the work itself in the place of its [`Ticket`]. There is none when its screen is gone already.
    pub fn whole(&self, order: Order<Ticket>) -> Option<Order<R::Work>> {
        let work = self.app.work_of(&order)?;
        let Order { number, by, permit, place, beside, .. } = order;
        Some(Order { number, work, by, permit, place, beside })
    }

    /// See [`System::lend`].
    pub fn lend(&mut self, place: Place) -> Option<<R::Here<M> as Seats<R, M>>::Held> {
        self.app.lend(place)
    }

    /// See [`System::give_back`].
    pub fn give_back(&mut self, place: Place, held: <R::Here<M> as Seats<R, M>>::Held) {
        self.app.give_back(place, held);
    }
}
