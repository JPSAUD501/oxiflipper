// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_rescue::DESCRIPTION;
use oxiflipper_ui::Language;
use oxiflipper_update::{Problem, Repaired};
use oxiflipper_updating::{Reader, Rest, Speed};

use crate::packages::{Package, Place};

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
    Install { place: Place, may_be_unsigned: bool, reader: Reader },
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
            | Self::Last
            | Self::Page { .. }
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
    /// The package cannot be installed. Nothing has changed.
    Refused(Problem),
    /// There is too little power to begin.
    BatteryIsLow,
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
    Restored {
        files: u32,
    },
    /// A file of ours that is not as it came.
    Changed(Place),
    Repaired(Repaired),
}

/// So many bytes of a picture come at once.
pub const ROWS: usize = 256;

/// How the last update ended.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Last {
    /// None for a word that this version does not know.
    pub result: Option<Outcome>,
    pub problem: Option<Problem>,
    pub name: Text<40>,
    pub folder: Text<64>,
    /// So many files that the person had changed are in the trash.
    pub thrown: u32,
    /// The package, when it is still there and says or shows what is new.
    pub story: Option<Place>,
    /// Only when it was asked for here.
    pub asked: Option<Asked>,
}

impl Last {
    /// The description of the package that it was about, whether it is still there or not.
    pub fn package(&self) -> Option<Place> {
        let place = Text::<200>::from_format(format_args!("{}/{DESCRIPTION}", self.folder.as_str()));
        Place::whole(place.as_str())
    }
}

/// What is written down as an update is asked for, because nobody knows it after the restart.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    pub from: Text<16>,
    /// "2026-12-25 14:30".
    pub date: Text<16>,
    pub by_program: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Done,
    /// The firmware is there, and its files for the card are not.
    WithoutFiles,
    /// Another firmware is there, or was until now.
    AnotherFirmware,
    Failed,
}

impl Outcome {
    const ALL: [Self; 4] = [Self::Done, Self::WithoutFiles, Self::AnotherFirmware, Self::Failed];

    /// As the updater writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::WithoutFiles => "without files",
            Self::AnotherFirmware => "another firmware",
            Self::Failed => "failed",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.name() == name)
    }
}
