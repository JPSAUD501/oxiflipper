// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Dial, Keyboard, Line};
use oxiflipper_ports::Region;

use crate::{Lists, folder::Folder, make::Making, name::Naming};

/// What only a few screens that belong together have to remember. Whoever comes next takes its place, and what is lost
/// is read again when the person goes back, so all of it needs no more room than the largest one.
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
    Region(Option<Region>),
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

    /// None until somebody looked.
    pub const fn region(&self) -> Option<Option<Region>> {
        match self {
            Self::Region(region) => Some(*region),
            _ => None,
        }
    }
}
