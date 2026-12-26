// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::Text;
use oxiflipper_packages::{Against, Agreed, Last, Package, Place};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::Language;
use oxiflipper_update::{Problem, Repaired};
use oxiflipper_updating::Reader;

#[derive(Clone, PartialEq, Eq, Debug)]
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
    /// Reads how the last update ended. One that is new is told now, and the next start does not bring it again.
    Last { is_new: bool },
    /// Reads a picture of those that the last package brought, counted from 0.
    Picture { at: u8 },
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recovery {
    /// The one of the chip, for a computer with a cable.
    Chip,
    /// Ours, with a light and three keys.
    Ours,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look
            | Self::WaitForCable
            | Self::Describe { .. }
            | Self::Check { .. }
            | Self::News { .. }
            // That the person knows it is a note of ours, and changes nothing of theirs.
            | Self::Last { .. }
            | Self::Picture { .. }
            | Self::Backups => Effect::Reads,
            Self::Save { .. } | Self::Repair { replaces: false } => Effect::Changes,
            // What is critical cannot be stopped, and most of this one can. Its screen says when it cannot any more.
            Self::Install { .. } | Self::Restore { .. } | Self::Repair { replaces: true } => Effect::Replaces,
            Self::Recovery(_) => Effect::Critical,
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
            Self::Last { .. } => "update.last",
            Self::Picture { .. } => "update.picture",
            Self::Backups => "settings.list",
            Self::Save { .. } => "settings.save",
            Self::Restore { .. } => "settings.restore",
            Self::Repair { .. } => "update.repair",
            Self::Recovery(_) => "device.recovery",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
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
    /// From here on it goes on by itself, over a restart.
    Installing,
    /// The next piece of a text.
    Text(Text<256>),
    Last(Last),
    /// What [`Work::Picture`] reads is so large, in dots, and there are so many of them.
    Picture {
        width: u8,
        height: u8,
        count: u8,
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
    Restored {
        files: u32,
    },
    /// A file of ours that is not as it came.
    Changed(Place),
    Repaired(Repaired),
}

/// So many bytes of a picture come at once.
pub const ROWS: usize = 256;
