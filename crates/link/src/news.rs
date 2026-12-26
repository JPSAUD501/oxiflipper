// SPDX-License-Identifier: GPL-3.0-only

//! What changed on the device, for a program that follows it.
//!
//! Only the last change of each thing is kept, as an older one says nothing that is still true. So nothing fills up, and
//! a program that is slow gets fewer events, and not old ones.

mod home;

use oxiflipper_protocol::oxi::{
    Event, EventCardChanged, EventLockChanged, EventScreenChanged, EventStopped, EventWhat,
};

use crate::{
    history::ago,
    jobs::Jobs,
    stops::{Place, Stops},
};
use home::HomeNews;

#[derive(Clone, Copy)]
struct Changed<T> {
    /// 0 for never.
    number: u32,
    at: u64,
    to: T,
}

pub(crate) struct News {
    last: u32,
    screen: Changed<u32>,
    lock: Changed<bool>,
    card: Changed<bool>,
    pub home: HomeNews,
    /// The last event of something that is no longer kept.
    lost: u32,
}

impl News {
    pub fn new() -> Self {
        Self {
            last: 0,
            screen: Changed { number: 0, at: 0, to: 0 },
            lock: Changed { number: 0, at: 0, to: false },
            card: Changed { number: 0, at: 0, to: false },
            home: HomeNews::new(),
            lost: 0,
        }
    }

    pub const fn last(&self) -> u32 {
        self.last
    }

    /// The number of the last time that the device was locked or unlocked.
    pub const fn locked_at(&self) -> u32 {
        self.lock.number
    }

    pub fn screen(&mut self, revision: u32, now: u64) {
        self.screen = Changed { number: self.next(), at: now, to: revision };
    }

    pub fn lock(&mut self, is_locked: bool, now: u64) {
        self.lock = Changed { number: self.next(), at: now, to: is_locked };
    }

    pub fn card(&mut self, has_card: bool, now: u64) {
        self.card = Changed { number: self.next(), at: now, to: has_card };
    }

    /// The number of a change that is kept elsewhere, as that of a job.
    pub fn next(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    pub fn lose(&mut self, number: u32) {
        self.lost = self.lost.max(number);
    }

    /// The first event after a number, for the program at a place. That Back stopped it is for no other one.
    pub fn after<'n>(
        &'n self,
        number: u32,
        jobs: &'n Jobs,
        stops: &Stops,
        place: Place,
        now: u64,
    ) -> Option<Event<'n>> {
        let Self { screen, lock, card, .. } = self;
        let of_jobs = jobs.iter().map(|job| job.event).chain(self.home.numbers());
        let stop = stops.event(place, now);
        let events = [screen.number, lock.number, card.number].into_iter().chain(of_jobs);
        let events = events.chain(stop.map(|(number, _)| number));
        let next = events.filter(|event| *event > number).min()?;
        let (at, what) = if next == screen.number {
            (screen.at, EventWhat::Screen(EventScreenChanged { revision: screen.to }))
        } else if next == lock.number {
            (lock.at, EventWhat::Lock(EventLockChanged { is_locked: lock.to }))
        } else if next == card.number {
            (card.at, EventWhat::Card(EventCardChanged { has_card: card.to }))
        } else if let Some(of_home) = self.home.event(next) {
            of_home
        } else if let Some((_, at)) = stop.filter(|(number, _)| next == *number) {
            (at, EventWhat::Stopped(EventStopped { again_after_ms: stops.left(place, now) }))
        } else {
            let job = jobs.iter().find(|job| job.event == next)?;
            (job.changed_at, EventWhat::Job(job.as_event(place, stops, now)))
        };
        Some(Event { number: next, ago_ms: ago(at, now), is_after_loss: self.lost > number, what })
    }
}
