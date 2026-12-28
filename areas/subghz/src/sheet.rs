// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Dial, Keyboard, Line};
use oxiflipper_ports::Region;
use oxiflipper_protocol::oxi::{SubghzBand, SubghzFound, SubghzMissing};
use oxiflipper_ui::Stays;

use crate::{
    Changes, Course, Given, Lists, finder::Finder, folder::Folder, lessons::Lesson, make::Making, name::Naming,
};

/// What only a few screens that belong together have to remember. Whoever comes next takes its place, and what is lost
/// is read again when the person goes back, so all of it needs no more room than the largest one.
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put it in, and the largest one is what it is for")]
pub(crate) enum Sheet {
    Nothing,
    Folder(Folder),
    /// The saved remotes one of which may be the old one, with the folders that they are in.
    Copies(Folder),
    /// The one that is, with its path.
    Old(Line),
    Naming(Naming),
    Making(Making),
    Counter(Keyboard),
    Frequencies {
        /// None until they were read.
        lists: Option<Lists>,
        dial: Option<Dial>,
    },
    /// None when nobody told the device where it is.
    Region {
        region: Option<Region>,
        /// In so many minutes it may send again in each band.
        waits: [u8; Region::BANDS],
    },
    /// What a program wants to change in a remote.
    Changes(Changes),
    /// The numbers that it wants a new one to have, and the path that is free when something has its name.
    New {
        given: Given,
        free: Option<Line>,
    },
    /// The file that it wants encrypted.
    Plain {
        from: Line,
        start: Option<[u8; 16]>,
        free: Option<Line>,
    },
    /// The recording that it wants a signal out of.
    Tape(Line),
    // What it gets, until it takes it.
    /// Which kinds of a maker the card does not have what they need for.
    Missing(Few<SubghzMissing, 8>),
    Finds(Few<SubghzFound, { Finder::MOST }>),
    /// How a receiver learns the remote that is open. Nothing for one that no receiver has to learn.
    Lesson {
        course: Option<Course>,
        lesson: Option<Lesson>,
    },
    Bands {
        country: [u8; 2],
        bands: Few<SubghzBand, { Region::BANDS }>,
    },
}

/// Up to so many of something.
#[derive(Stays)]
pub(crate) struct Few<T, const MOST: usize> {
    all: [T; MOST],
    count: usize,
}

impl<T: Copy + Default, const MOST: usize> Default for Few<T, MOST> {
    fn default() -> Self {
        Self { all: [T::default(); MOST], count: 0 }
    }
}

impl<T: Copy + Default, const MOST: usize> FromIterator<T> for Few<T, MOST> {
    /// What there is no room for is left out.
    fn from_iter<I: IntoIterator<Item = T>>(from: I) -> Self {
        let mut few = Self::default();
        from.into_iter().take(MOST).for_each(|one| few.add(one));
        few
    }
}

impl<T, const MOST: usize> Few<T, MOST> {
    /// As long as there is room.
    pub fn add(&mut self, one: T) {
        if let Some(place) = self.all.get_mut(self.count) {
            *place = one;
            self.count += 1;
        }
    }

    pub fn all(&self) -> &[T] {
        &self.all[..self.count]
    }
}

impl Sheet {
    /// Once all of it was read.
    pub const fn folder(&self) -> Option<&Folder> {
        match self {
            Self::Folder(folder) if folder.is_read => Some(folder),
            _ => None,
        }
    }

    pub const fn copies(&self) -> Option<&Folder> {
        match self {
            Self::Copies(copies) if copies.is_read => Some(copies),
            _ => None,
        }
    }

    pub const fn old(&self) -> Option<&Line> {
        match self {
            Self::Old(path) => Some(path),
            _ => None,
        }
    }

    pub const fn naming(&self) -> Option<&Naming> {
        match self {
            Self::Naming(naming) | Self::Making(Making { naming, .. }) => Some(naming),
            _ => None,
        }
    }

    pub const fn naming_mut(&mut self) -> Option<&mut Naming> {
        match self {
            Self::Naming(naming) | Self::Making(Making { naming, .. }) => Some(naming),
            _ => None,
        }
    }

    /// The letters that are typed now, wherever they go.
    pub const fn keyboard(&self) -> Option<&Keyboard> {
        match self {
            Self::Naming(naming) | Self::Making(Making { naming, .. }) => naming.keyboard.as_ref(),
            Self::Counter(keyboard) => Some(keyboard),
            _ => None,
        }
    }

    pub const fn keyboard_mut(&mut self) -> Option<&mut Keyboard> {
        match self {
            Self::Naming(naming) | Self::Making(Making { naming, .. }) => naming.keyboard.as_mut(),
            Self::Counter(keyboard) => Some(keyboard),
            _ => None,
        }
    }

    pub const fn lists(&self) -> Option<&Lists> {
        match self {
            Self::Frequencies { lists, .. } => lists.as_ref(),
            _ => None,
        }
    }

    pub fn set_lists(&mut self, new: Lists) {
        match self {
            Self::Frequencies { lists, .. } => *lists = Some(new),
            _ => *self = Self::Frequencies { lists: Some(new), dial: None },
        }
    }

    pub const fn dial(&self) -> Option<&Dial> {
        match self {
            Self::Frequencies { dial, .. } => dial.as_ref(),
            _ => None,
        }
    }

    pub const fn dial_mut(&mut self) -> Option<&mut Dial> {
        match self {
            Self::Frequencies { dial, .. } => dial.as_mut(),
            _ => None,
        }
    }

    pub fn set_dial(&mut self, new: Dial) {
        match self {
            Self::Frequencies { dial, .. } => *dial = Some(new),
            _ => *self = Self::Frequencies { lists: None, dial: Some(new) },
        }
    }

    /// A constant of it would be as large as the largest sheet.
    pub fn no_region() -> Self {
        Self::Region { region: None, waits: [0; Region::BANDS] }
    }

    /// None until somebody looked.
    pub const fn region(&self) -> Option<Option<Region>> {
        match self {
            Self::Region { region, .. } => Some(*region),
            _ => None,
        }
    }
}
