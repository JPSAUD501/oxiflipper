// SPDX-License-Identifier: GPL-3.0-only

//! What changed on the device, for a program that follows it.
//!
//! Only the last change of each thing is kept, as an older one says nothing that is still true. So nothing fills up, and
//! a program that is slow gets fewer events, and not old ones.

mod home;

use oxiflipper_protocol::oxi::{
    Event, EventAlarmsChanged, EventCardChanged, EventLockChanged, EventScreenChanged, EventSettingChanged,
    EventStopped, EventWhat,
};

use crate::{
    Words,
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
    /// The last one that changed, with its value.
    setting: Changed<(Words<48>, Words<96>)>,
    /// When the one that rings was set to ring.
    alarms: Changed<Option<(u8, u8)>>,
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
            setting: Changed { number: 0, at: 0, to: (Words::EMPTY, Words::EMPTY) },
            alarms: Changed { number: 0, at: 0, to: None },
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

    pub fn setting(&mut self, key: &str, value: &str, now: u64) {
        // Another one that nobody heard of yet is still true, and there is no place for it.
        if self.setting.to.0.as_str() != key {
            self.lose(self.setting.number);
        }
        self.setting = Changed { number: self.next(), at: now, to: (Words::end_of(key), Words::end_of(value)) };
    }

    pub fn alarms(&mut self, rings: Option<(u8, u8)>, now: u64) {
        self.alarms = Changed { number: self.next(), at: now, to: rings };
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
        jobs: &'n Jobs<'_>,
        stops: &Stops<'_>,
        place: Place,
        now: u64,
    ) -> Option<Event<'n>> {
        let Self { screen, lock, card, setting, alarms, .. } = self;
        let stop = stops.event(place, now);
        let mut next = u32::MAX;
        let mut see = |event: u32| next = if event > number { next.min(event) } else { next };
        for event in [screen.number, lock.number, card.number, setting.number, alarms.number] {
            see(event);
        }
        jobs.iter().for_each(|job| see(job.event));
        self.home.numbers().for_each(&mut see);
        stop.iter().for_each(|(event, _)| see(*event));
        if next == u32::MAX {
            return None;
        }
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
        } else if next == setting.number {
            let (key, value) = &setting.to;
            (setting.at, EventWhat::Setting(EventSettingChanged { key: key.as_str(), value: value.as_str() }))
        } else if next == alarms.number {
            let (hour, minute) = alarms.to.map_or((0, 0), |(hour, minute)| (hour.into(), minute.into()));
            let changed = EventAlarmsChanged { is_ringing: alarms.to.is_some(), hour, minute };
            (alarms.at, EventWhat::Alarms(changed))
        } else {
            let job = jobs.iter().find(|job| job.event == next)?;
            (job.changed_at, EventWhat::Job(job.as_event(place, stops, now)))
        };
        Some(Event { number: next, ago_ms: ago(at, now), is_after_loss: self.lost > number, what })
    }
}
