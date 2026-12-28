// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::Entry;

/// What decides which animations may play now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Conditions {
    /// How annoyed the dolphin is, from 0 to 14.
    pub butthurt: u8,
    /// From 1 to 30.
    pub level: u8,
    /// The person wants to see them all, whatever the level and the mood.
    pub shows_all: bool,
    pub is_battery_tired: bool,
    pub has_card: bool,
}

/// What the list has to choose from. It goes through the list once to add up the weights, and the [`Draw`] that comes out
/// goes through the same list once more. So the list does not have to be in memory.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tally {
    playing: Group,
    others: Group,
}

#[derive(Clone, Copy, Default, Debug)]
struct Group {
    count: u32,
    weight: u32,
}

/// Finds in the list the animation that chance chose.
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    /// Only the one that plays now can play.
    again: bool,
    /// Nobody has a weight, so all count the same.
    alike: bool,
    /// How much weight is still to go by. None when it was found.
    left: Option<u32>,
}

impl Conditions {
    pub fn allow(&self, entry: &Entry<'_>) -> bool {
        let is_its_time = match entry.name {
            Entry::BROKEN => false,
            Entry::TIRED_BATTERY => self.is_battery_tired,
            Entry::NO_CARD => !self.has_card,
            _ => true,
        };
        is_its_time && (self.shows_all || (entry.butthurt.has(self.butthurt) && entry.level.has(self.level)))
    }
}

impl Tally {
    /// Counts one that may play. `is_playing` is for the one that plays now, which only plays again if there is no other.
    pub fn add(&mut self, weight: u8, is_playing: bool) {
        let group = if is_playing { &mut self.playing } else { &mut self.others };
        group.count += 1;
        group.weight = group.weight.saturating_add(weight.into());
    }

    /// None when nothing may play. `chance` is any number. Each one comes as often as its weight says, as in Momentum.
    pub fn draw(self, chance: u32) -> Option<Draw> {
        let again = self.others.count == 0;
        let group = if again { self.playing } else { self.others };
        let alike = group.weight == 0;
        let whole = if alike { group.count } else { group.weight };
        Some(Draw { again, alike, left: Some(chance.checked_rem(whole)?) })
    }
}

impl Draw {
    /// Whether it is this one. It says yes once, and is asked about the same animations as the [`Tally`], in the same
    /// order.
    pub fn takes(&mut self, weight: u8, is_playing: bool) -> bool {
        if is_playing != self.again {
            return false;
        }
        let Some(left) = self.left else { return false };
        self.left = left.checked_sub(if self.alike { 1 } else { weight.into() });
        self.left.is_none()
    }
}
