// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::Text;
use oxiflipper_packages::{Against, Agreed, Last, Package, Place};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::{Language, Needs, Stays};
use oxiflipper_update::{Problem, Repaired, Restored};
use oxiflipper_updating::{Reader, Rest, Speed};

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Finds the packages on the card.
    Look,
    /// Waits until the device gets power from a cable.
    WaitForCable,
    /// Reads the description of the package that a file belongs to.
    Describe { place: Place },
    /// Reads all of a package.
    Check { place: Place },
    /// Reads all of a package, and restarts the device to install it. Until [`Found::Installing`] it can be stopped, and
    /// nothing has changed.
    Install { place: Place, agreed: Agreed, reader: Reader },
    /// Reads what is new in a package.
    News { place: Place, language: Language },
    /// Reads how the last update ended.
    Last,
    /// Reads one thing that is new in a package, counted from 0, and the picture that it brings for it. It can have others
    /// for who did not have Oxiflipper before.
    Page { place: Place, is_first: bool, at: u8, language: Language },
    /// Finds the copies of the settings.
    Backups,
    /// Copies the settings, to a file with the date in its name when no other one is given.
    Save { to: Option<Place> },
    /// Saves the settings of now, and puts those of a copy in their place.
    Restore { from: Place },
    /// Puts back the files that came with this version.
    Repair { replaces: bool },
    /// Restarts the device without its firmware.
    Recovery(Recovery),
}

/// Where the device can be without its firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Recovery {
    /// The one of the chip, for a computer with a cable.
    Chip,
    /// Ours, with a light and three keys.
    Ours,
}

impl Work {
    /// Whether it reads a whole package or puts something back, for which whoever does it needs a
    /// [`Workspace`](oxiflipper_update::Workspace).
    pub const fn needs_space(&self) -> bool {
        matches!(self, Self::Check { .. } | Self::Install { .. } | Self::Restore { .. } | Self::Repair { .. })
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look
            | Self::WaitForCable
            | Self::Describe { .. }
            | Self::Check { .. }
            | Self::News { .. }
            | Self::Last
            | Self::Page { .. }
            | Self::Backups => Effect::Reads,
            Self::Save { .. } | Self::Repair { replaces: false } => Effect::Changes,
            // What is critical cannot be stopped, and most of this one can. Its screen says when it cannot any more.
            Self::Install { .. } | Self::Restore { .. } | Self::Repair { replaces: true } => Effect::Replaces,
            Self::Recovery(_) => Effect::Critical,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Look
            | Self::WaitForCable
            | Self::Describe { .. }
            | Self::Check { .. }
            | Self::Install { .. }
            | Self::News { .. }
            | Self::Last
            | Self::Page { .. }
            | Self::Backups
            | Self::Save { .. }
            | Self::Restore { .. }
            | Self::Repair { .. }
            | Self::Recovery(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look => "update.list",
            Self::WaitForCable => "update.cable",
            Self::Describe { .. } => "update.describe",
            Self::Check { .. } => "update.check",
            Self::Install { .. } => "update.install",
            Self::News { .. } => "update.news",
            Self::Last => "update.last",
            Self::Page { .. } => "update.page",
            Self::Backups => "settings.list",
            Self::Save { .. } => "settings.save",
            Self::Restore { .. } => "settings.restore",
            Self::Repair { .. } => "update.repair",
            Self::Recovery(_) => "device.recovery",
        }
    }
}

/// So many bytes of a picture come at once.
pub const ROWS: usize = 256;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the texts in")]
pub enum Found {
    Package(Package),
    /// There was an update before.
    HasLast,
    /// There is one that has a path which is too long, so nothing can name it.
    Unnamed,
    /// All of the package was read, and it can be installed.
    Fits {
        kilobytes: u32,
    },
    /// All that speaks against installing it. Nothing has changed.
    Against(Against),
    /// The word for the updater did not get to the card. Nothing has changed.
    NotBegun(Problem),
    /// How fast this card was read when a package was checked before.
    Speed(Speed),
    /// From here on it goes on by itself, over a restart. The updater finds the same on the card.
    Installing(Rest),
    /// The next piece of a text.
    Text(Text<256>),
    Last(Last),
    /// So many things are new: see [`Work::Page`].
    Pages(u8),
    /// The picture of this one is so large, in dots.
    Picture {
        width: u8,
        height: u8,
    },
    /// The next rows of it. The first dot of a byte is its lowest bit.
    Rows([u8; ROWS]),
    /// The name of a copy of the settings.
    Backup(Text<40>),
    /// The settings are in this file.
    Saved {
        place: Place,
        bytes: u32,
    },
    Restored(Restored),
    /// A file of ours that is not as it came.
    Changed(Place),
    Repaired(Repaired),
}
