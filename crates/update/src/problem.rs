// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_rescue::Unread;
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

/// What was being done.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Step {
    /// Read the description.
    Package,
    /// Check all of its files.
    Check,
    /// Save the settings.
    Save,
    /// Look at the radio stack.
    Bluetooth,
    /// Look at the option bytes.
    Options,
    Write,
    /// Read back what was written.
    Compare,
    /// Take away the files of the version before.
    Clean,
    /// Put in the new files.
    Files,
    /// Find the settings of before again. The new firmware does that, and not the updater.
    Restore,
}

/// Why it did not work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Reason {
    /// A part of the package is missing, or is not what it should be at all.
    NotWhole,
    /// A sum does not fit.
    Damaged,
    /// It is for the hardware with this number, and not for this one.
    OtherModel(u32),
    TooOld(u32),
    /// A piece would go where nothing of ours may be written.
    Outside,
    CardRead,
    CardWrite,
    /// So many KB more are needed. It is 0 when nobody counted them.
    NoRoom(u32),
    /// The chip did not take a page.
    NotWritten,
    /// What was written reads back different.
    NotEqual,
    /// The option bytes are not the usual ones.
    ChipOptions,
    Unknown,
}

/// Which file it was about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Part {
    /// The one that says which package to install.
    Pointer,
    Description,
    Loader,
    Firmware,
    Radio,
    Resources,
    Backup,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Problem {
    pub step: Step,
    pub reason: Reason,
    pub part: Option<Part>,
    /// How far the step was.
    pub percent: u8,
}

impl Step {
    pub const fn problem(self, reason: Reason) -> Problem {
        Problem { step: self, reason, part: None, percent: 0 }
    }

    /// The one with this name.
    pub fn named(name: &str) -> Option<Self> {
        use Step::*;
        [Package, Check, Save, Bluetooth, Options, Write, Compare, Clean, Files, Restore]
            .into_iter()
            .find(|step| step.name() == name)
    }

    /// The name that an agent gets.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::Check => "check",
            Self::Save => "save",
            Self::Bluetooth => "bluetooth",
            Self::Options => "options",
            Self::Write => "write",
            Self::Compare => "compare",
            Self::Clean => "clean",
            Self::Files => "files",
            Self::Restore => "restore",
        }
    }
}

impl Part {
    pub fn named(name: &str) -> Option<Self> {
        use Part::*;
        [Pointer, Description, Loader, Firmware, Radio, Resources, Backup].into_iter().find(|part| part.name() == name)
    }

    /// The name that the file has in most packages.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pointer => ".fupdate",
            Self::Description => "update.fuf",
            Self::Loader => "updater.bin",
            Self::Firmware => "firmware.dfu",
            Self::Radio => "radio.bin",
            Self::Resources => "resources.tar.gz",
            Self::Backup => "backup.tar",
        }
    }
}

impl Reason {
    /// The one with this name. A name does not say a number, so that is 0.
    pub fn named(name: &str) -> Option<Self> {
        use Reason::*;
        [
            NotWhole,
            Damaged,
            OtherModel(0),
            TooOld(0),
            Outside,
            CardRead,
            CardWrite,
            NoRoom(0),
            NotWritten,
            NotEqual,
            ChipOptions,
            Unknown,
        ]
        .into_iter()
        .find(|reason| reason.name() == name)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::NotWhole => "not-whole",
            Self::Damaged => "damaged",
            Self::OtherModel(_) => "other-model",
            Self::TooOld(_) => "too-old",
            Self::Outside => "outside",
            Self::CardRead => "card-read",
            Self::CardWrite => "card-write",
            Self::NoRoom(_) => "no-room",
            Self::NotWritten => "not-written",
            Self::NotEqual => "not-equal",
            Self::ChipOptions => "chip-options",
            Self::Unknown => "unknown",
        }
    }

    /// For a file that was only read. One that is not there makes the package not whole.
    pub(crate) const fn reading(error: Error) -> Self {
        match error {
            Error::NotFound | Error::IsAFolder | Error::NotAFolder | Error::BadName => Self::NotWhole,
            _ => Self::CardRead,
        }
    }

    pub(crate) const fn writing(error: Error) -> Self {
        match error {
            Error::Full | Error::FolderFull => Self::NoRoom(0),
            _ => Self::CardWrite,
        }
    }
}

impl From<Unread> for Reason {
    fn from(unread: Unread) -> Self {
        match unread {
            Unread::NotWhole => Self::NotWhole,
            Unread::TooOld(version) => Self::TooOld(version),
        }
    }
}

impl Problem {
    pub const fn with(self, part: Part) -> Self {
        Self { part: Some(part), ..self }
    }

    pub const fn at(self, percent: u8) -> Self {
        Self { percent, ..self }
    }

    /// The number of the step and the percentage that Momentum shows for the same, so that its help can be found
    /// (**Read** in `applications/system/updater/util/update_task.c` and `.h`). Its text for one that we do not have is
    /// chosen by the range that the percentage is in.
    pub const fn code(&self) -> (u8, u8) {
        let step = match (self.step, self.part) {
            (Step::Package, _) => 1,
            (Step::Save, _) => 2,
            (Step::Check, Some(Part::Radio)) => 3,
            (Step::Bluetooth, _) => 7,
            (Step::Options, _) => 8,
            (Step::Check, Some(Part::Loader | Part::Resources)) => 1,
            (Step::Check, _) => 9,
            (Step::Write, _) => 10,
            (Step::Compare, _) => 11,
            (Step::Clean, _) => 13,
            (Step::Restore, _) => 12,
            (Step::Files, _) => 15,
        };
        let percent = match (step, self.reason, self.part) {
            (1, Reason::TooOld(_), _) => 40,
            (1, Reason::OtherModel(_), _) => 50,
            (1, Reason::NotWhole, Some(Part::Firmware)) => 60,
            (1, Reason::NotWhole, Some(Part::Radio)) => 80,
            (1, Reason::CardRead, _) | (1, _, Some(Part::Pointer)) => 20,
            (1, ..) => 30,
            (3, Reason::Damaged, _) => 99,
            (9, Reason::NotWhole, _) => 0,
            (9, Reason::CardRead, _) => 50,
            (9, ..) => 98,
            _ => self.percent,
        };
        (step, percent)
    }
}
