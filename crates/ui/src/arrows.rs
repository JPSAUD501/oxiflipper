// SPDX-License-Identifier: GPL-3.0-only

//! What the arrows open from the screen of the dolphin, and what else the person has at home.

use oxiflipper_design::{Key, Text};
use oxiflipper_stays::Stays;

use crate::{
    dolphin::{Dolphin, Group},
    favorites::{Favorites, Target},
    look::Digest,
};

/// One of the eight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arrow {
    pub key: Key,
    pub is_held: bool,
}

impl Arrow {
    /// In the order of the file of the other firmware.
    pub const ALL: [Self; 8] = [
        Self { key: Key::Up, is_held: false },
        Self { key: Key::Down, is_held: false },
        Self { key: Key::Right, is_held: false },
        Self { key: Key::Left, is_held: false },
        Self { key: Key::Up, is_held: true },
        Self { key: Key::Down, is_held: true },
        Self { key: Key::Right, is_held: true },
        Self { key: Key::Left, is_held: true },
    ];

    /// What it comes with, as in the other firmware. The names are those of `oxiflipper-shortcuts`.
    fn first(self) -> Option<Target> {
        let action = |name| Some(Target::Action(Text::of(name)));
        match (self.key, self.is_held) {
            (Key::Up, false) => action("shortcuts"),
            (Key::Down, false) => Some(Target::Place(Text::of("files"))),
            (Key::Left, false) => action("clock"),
            (Key::Right, false) => action("dolphin"),
            (Key::Left, true) => action("lock"),
            (Key::Right, true) => action("this_flipper"),
            _ => None,
        }
    }
}

#[derive(Clone, Stays)]
pub struct Arrows {
    targets: [Option<Target>; Arrow::ALL.len()],
    is_new: bool,
}

impl Default for Arrows {
    fn default() -> Self {
        Self { targets: Arrow::ALL.map(Arrow::first), is_new: false }
    }
}

impl Arrows {
    /// Nothing for one that is empty.
    pub fn get(&self, arrow: Arrow) -> Option<&Target> {
        let place = Arrow::ALL.iter().position(|one| *one == arrow)?;
        self.targets[place].as_ref()
    }

    /// The person chose it, so whoever keeps the file has something to write.
    pub fn set(&mut self, arrow: Arrow, target: Option<Target>) {
        self.bring(arrow, target);
        self.is_new = true;
    }

    /// As the file has it.
    pub fn bring(&mut self, arrow: Arrow, target: Option<Target>) {
        if let Some(place) = Arrow::ALL.iter().position(|one| *one == arrow) {
            self.targets[place] = target;
        }
    }

    /// What was at `from` is at `to` now, with all that is in it.
    pub fn moved(&mut self, from: &str, to: &str) {
        for target in self.targets.iter_mut().flatten() {
            if let Some(there) = target.moved(from, to) {
                (*target, self.is_new) = (there, true);
            }
        }
    }

    pub fn reset(&mut self) {
        for (target, arrow) in self.targets.iter_mut().zip(Arrow::ALL) {
            *target = arrow.first();
        }
        self.is_new = true;
    }

    /// Another number whenever one of them opens something else, for whoever read them.
    pub fn revision(&self) -> u32 {
        let mut digest = Digest::new();
        self.targets.iter().for_each(|target| digest.add(&target.as_ref().map_or(0, Target::id).to_le_bytes()));
        digest.sum()
    }

    /// Whether they are to be written, once.
    pub fn take_new(&mut self) -> bool {
        core::mem::take(&mut self.is_new)
    }
}

/// What the person has at home, beside the favorites.
#[derive(Default, Stays)]
pub struct AtHome {
    /// The rows of the main menu. Until its file is read, the menu is as it comes.
    pub menu: Favorites,
    pub arrows: Arrows,
    pub dolphin: Dolphin,
    /// Something of this group was saved, and nobody looked yet whether it is the first one.
    pub saved: Option<Group>,
}
