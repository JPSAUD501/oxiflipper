// SPDX-License-Identifier: GPL-3.0-only

//! What changed of what the person has at home, and of what the device itself has to say.

use oxiflipper_protocol::oxi::{
    EventBatteryChanged, EventDolphinChanged, EventHomeChanged, EventHomeChangedList, EventNoticeChanged, EventWhat,
};

use super::Changed;
use crate::Words;

const LISTS: [EventHomeChangedList; 3] =
    [EventHomeChangedList::Favorites, EventHomeChangedList::Menu, EventHomeChangedList::Arrows];

pub(crate) struct HomeNews {
    /// The revision of each of [`LISTS`].
    lists: [Changed<u32>; LISTS.len()],
    dolphin: Changed<(u8, bool)>,
    /// The last one that came or went.
    notice: Changed<(Words<32>, bool)>,
    battery: Changed<(u8, bool)>,
}

impl HomeNews {
    pub const fn new() -> Self {
        Self {
            lists: [Changed { number: 0, at: 0, to: 0 }; _],
            dolphin: Changed { number: 0, at: 0, to: (0, false) },
            notice: Changed { number: 0, at: 0, to: (Words::EMPTY, false) },
            battery: Changed { number: 0, at: 0, to: (0, false) },
        }
    }

    pub fn list(&mut self, number: u32, at: u64, list: EventHomeChangedList, revision: u32) {
        for (one, place) in LISTS.into_iter().zip(&mut self.lists) {
            if one == list {
                *place = Changed { number, at, to: revision };
            }
        }
    }

    pub const fn dolphin(&mut self, number: u32, at: u64, level: u8, is_ready: bool) {
        self.dolphin = Changed { number, at, to: (level, is_ready) };
    }

    /// Gives the number of the event that this one takes the place of, though it is about another notice.
    pub fn notice(&mut self, number: u32, at: u64, name: &str, is_there: bool) -> u32 {
        let name = Words::end_of(name);
        let lost = if self.notice.to.0 == name { 0 } else { self.notice.number };
        self.notice = Changed { number, at, to: (name, is_there) };
        lost
    }

    pub const fn battery(&mut self, number: u32, at: u64, percent: u8, is_charging: bool) {
        self.battery = Changed { number, at, to: (percent, is_charging) };
    }

    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        let lists = self.lists.iter().map(|list| list.number);
        lists.chain([self.dolphin.number, self.notice.number, self.battery.number])
    }

    /// The one with this number, and when it was.
    pub fn event(&self, number: u32) -> Option<(u64, EventWhat<'_>)> {
        let Self { lists, dolphin, notice, battery } = self;
        if let Some((list, changed)) = LISTS.into_iter().zip(lists).find(|(_, changed)| changed.number == number) {
            return Some((changed.at, EventWhat::Home(EventHomeChanged { list, revision: changed.to })));
        }
        if dolphin.number == number {
            let (level, is_ready) = dolphin.to;
            Some((dolphin.at, EventWhat::Dolphin(EventDolphinChanged { level: level.into(), is_ready })))
        } else if notice.number == number {
            let (name, is_there) = &notice.to;
            let changed = EventNoticeChanged { name: name.as_str(), is_there: *is_there };
            Some((notice.at, EventWhat::Notice(changed)))
        } else if battery.number == number {
            let (percent, is_charging) = battery.to;
            Some((battery.at, EventWhat::Battery(EventBatteryChanged { percent: percent.into(), is_charging })))
        } else {
            None
        }
    }
}
