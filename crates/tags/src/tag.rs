// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Hold, Icon, Line};
use oxiflipper_ui::{Both, Language, Stays};

use crate::{Extra, Facts, Menu};

/// What an area read, or has in a file, as far as these screens need to know it.
pub trait Tag {
    /// What a row of the area leads to.
    type Does: Copy + 'static;

    const SORT: Sort;

    fn icon(&self) -> Icon;

    /// Its type, as a part of the name of a file: "EM4100".
    fn kind(&self) -> Line;

    /// The type and what tells it from another one: "H10301 12/34567".
    fn title(&self) -> Line;

    /// All that is known of it, line by line.
    fn facts(&self, language: Language) -> Facts;

    /// The rows that only this area has in one of the menus. They come first.
    fn rows(&self, menu: Menu) -> &'static [Extra<Self::Does>];

    /// The one that comes after all the others.
    fn last_row(&self, _: Menu) -> Option<Extra<Self::Does>> {
        None
    }
}

/// What the person holds in the hand. In Portuguese the words follow its gender.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Sort {
    Card,
    /// It goes on the pins.
    Key,
}

impl Sort {
    pub(crate) const fn say(self, card: Both, key: Both) -> Both {
        match self {
            Self::Card => card,
            Self::Key => key,
        }
    }

    /// How it is held to the device.
    pub const fn to_device(self) -> Hold {
        match self {
            Self::Card => Hold::Card,
            Self::Key => Hold::Key,
        }
    }

    /// How the device is held to a reader for it.
    pub const fn to_reader(self) -> Hold {
        match self {
            Self::Card => Hold::Reader,
            Self::Key => Hold::KeyReader,
        }
    }
}
