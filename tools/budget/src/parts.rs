// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that come from the card, and how large each may be. A part is a group of screens with their
//! work, and one line in `firmware/modules`.
//!
//! With a program connected, the session takes 16,794 bytes of the arena, the room of Home 5,148, the room of the area that
//! is open 9,216, and its job 10,240. Some more stay free for the gaps between them. What is left is for the code of one
//! part, with its tables and its data. What a part asks for while it runs, such as the workspace of an update, is not in
//! the program and not counted.

#[derive(Clone, Copy)]
pub enum Kind {
    Any,
    /// It hears 125 kHz, so the rings of its job are 4 KB longer.
    Hears125,
    /// It picks, names, places or deletes for another area, whose room stays meanwhile.
    Errand,
    /// It is open beside a script and the engine that runs it.
    BesideScript,
}

impl Kind {
    /// In bytes of memory, with an arena of this size.
    pub const fn most(self, arena: u64) -> u64 {
        let beside = match self {
            Self::Any => 43_264,
            Self::Hears125 => 46_264,
            Self::Errand => 51_264,
            Self::BesideScript => return 10_240,
        };
        arena.saturating_sub(beside)
    }
}

/// The parts that there will be, so that one that is missing is said. Whoever makes a part, cuts it in two or names it
/// otherwise changes its line. A program that is not here is held to what any part may take.
pub const PLANNED: &[(&str, Kind)] = &[
    ("badusb", Kind::Any),
    ("badusb-script", Kind::Any),
    ("computer", Kind::Any),
    ("diagnostics", Kind::Any),
    ("diagnostics-reach", Kind::Any),
    ("files", Kind::Any),
    ("files-errands", Kind::Errand),
    ("files-jobs", Kind::Any),
    ("files-unpack", Kind::Any),
    ("find", Kind::Any),
    ("ibutton", Kind::Any),
    ("infrared", Kind::Any),
    ("infrared-agent", Kind::Any),
    ("infrared-edit", Kind::Any),
    ("infrared-learn", Kind::Any),
    ("infrared-save", Kind::Any),
    ("infrared-universal", Kind::Any),
    ("login", Kind::Any),
    ("look", Kind::Any),
    ("mods", Kind::Any),
    ("nfc-card", Kind::Any),
    ("nfc-copy", Kind::Any),
    ("nfc-read", Kind::Any),
    ("nfc-saved", Kind::Any),
    ("pins", Kind::Any),
    ("pins-wired", Kind::Any),
    ("rfid", Kind::Hears125),
    ("rfid-copy", Kind::Hears125),
    ("rfid-tools", Kind::Hears125),
    ("scripts", Kind::Any),
    ("scripts-running", Kind::BesideScript),
    ("subghz", Kind::Any),
    ("subghz-agent-decode", Kind::Any),
    ("subghz-agent-listen", Kind::Any),
    ("subghz-agent-look", Kind::Any),
    ("subghz-agent-new", Kind::Any),
    ("subghz-agent-send", Kind::Any),
    ("subghz-choose", Kind::Any),
    ("subghz-counter", Kind::Any),
    ("subghz-details", Kind::Any),
    ("subghz-found", Kind::Any),
    ("subghz-inside", Kind::Any),
    ("subghz-learn", Kind::Any),
    ("subghz-listen", Kind::Any),
    ("subghz-name", Kind::Any),
    ("subghz-new", Kind::Any),
    ("subghz-record", Kind::Any),
    ("subghz-record-name", Kind::Any),
    ("subghz-saved", Kind::Any),
    ("subghz-search", Kind::Any),
    ("subghz-settings", Kind::Any),
    ("subghz-teach", Kind::Any),
    ("update", Kind::Any),
    ("update-install", Kind::Any),
    ("update-repair", Kind::Any),
    ("update-restore", Kind::Any),
];

pub fn kind_of(name: &str) -> Kind {
    PLANNED.iter().find(|(planned, _)| *planned == name).map_or(Kind::Any, |(_, kind)| *kind)
}

/// The parts that are larger than that and still have to be cut. The loader has no room for one of them, so nobody gives
/// a person an area that is in here. Whoever cuts one takes its name out.
const TO_BE_CUT: &[&str] = &[
    "files-errands",
    "files-jobs",
    "rfid",
    "rfid-copy",
    "rfid-tools",
    "subghz",
    "subghz-agent-decode",
    "subghz-agent-listen",
    "subghz-agent-look",
    "subghz-agent-new",
    "subghz-agent-send",
    "subghz-counter",
    "subghz-details",
    "subghz-found",
    "subghz-inside",
    "subghz-learn",
    "subghz-listen",
    "subghz-name",
    "subghz-new",
    "subghz-record",
    "subghz-record-name",
    "subghz-saved",
    "subghz-settings",
    "subghz-teach",
];

pub fn is_to_be_cut(name: &str) -> bool {
    TO_BE_CUT.contains(&name)
}
