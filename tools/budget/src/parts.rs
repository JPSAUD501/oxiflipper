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
    ("files-unpacking", Kind::Any),
    ("find", Kind::Any),
    ("ibutton", Kind::Any),
    ("infrared", Kind::Any),
    ("infrared-agent", Kind::Any),
    ("infrared-editing", Kind::Any),
    ("infrared-learning", Kind::Any),
    ("infrared-saving", Kind::Any),
    ("infrared-universal", Kind::Any),
    ("login", Kind::Any),
    ("look", Kind::Any),
    ("mods", Kind::Any),
    ("nfc", Kind::Any),
    ("nfc-act", Kind::Any),
    ("nfc-act-number", Kind::Any),
    ("nfc-act-other", Kind::Any),
    ("nfc-begin", Kind::Any),
    ("nfc-change", Kind::Any),
    ("nfc-change-other", Kind::Any),
    ("nfc-copy", Kind::Any),
    ("nfc-desfire", Kind::Any),
    ("nfc-desfire-facts", Kind::Any),
    ("nfc-desfire-more", Kind::Any),
    ("nfc-draft", Kind::Any),
    ("nfc-draft-other", Kind::Any),
    ("nfc-felica", Kind::Any),
    ("nfc-felica-facts", Kind::Any),
    ("nfc-felica-more", Kind::Any),
    ("nfc-memory", Kind::Any),
    ("nfc-open", Kind::Any),
    ("nfc-read-blocks", Kind::Any),
    ("nfc-read-other", Kind::Any),
    ("nfc-save", Kind::Any),
    ("nfc-save-other", Kind::Any),
    ("nfc-scan", Kind::Any),
    ("nfc-tag", Kind::Any),
    ("nfc-tag-facts", Kind::Any),
    ("nfc-tag-memory", Kind::Any),
    ("nfc-tag-more", Kind::Any),
    ("nfc-talk", Kind::Any),
    ("nfc-ticket", Kind::Any),
    ("nfc-ticket-facts", Kind::Any),
    ("nfc-ticket-more", Kind::Any),
    ("nfc-unlock", Kind::Any),
    ("nfc-unlock-felica", Kind::Any),
    ("nfc-unlock-slix", Kind::Any),
    ("pins", Kind::Any),
    ("pins-wired", Kind::Any),
    ("rfid-read", Kind::Hears125),
    ("rfid-write", Kind::Hears125),
    ("scripts", Kind::Any),
    ("scripts-running", Kind::BesideScript),
    ("subghz", Kind::Any),
    ("subghz-chooses", Kind::Any),
    ("subghz-counts", Kind::Any),
    ("subghz-decodes-for-program", Kind::Any),
    ("subghz-finds", Kind::Any),
    ("subghz-hears", Kind::Any),
    ("subghz-hears-for-program", Kind::Any),
    ("subghz-learns", Kind::Any),
    ("subghz-looks-for-program", Kind::Any),
    ("subghz-looks-inside", Kind::Any),
    ("subghz-makes", Kind::Any),
    ("subghz-makes-for-program", Kind::Any),
    ("subghz-names", Kind::Any),
    ("subghz-names-recording", Kind::Any),
    ("subghz-opens", Kind::Any),
    ("subghz-records", Kind::Any),
    ("subghz-searches", Kind::Any),
    ("subghz-sends-for-program", Kind::Any),
    ("subghz-sets", Kind::Any),
    ("subghz-teaches", Kind::Any),
    ("subghz-tells", Kind::Any),
    ("update", Kind::Any),
];

/// Parts that are still larger than what they may take. The device says that there is no room for one that does not open.
/// Whoever makes one smaller takes its line away, and then it is held to what it may take.
const STILL_TOO_LARGE: &[&str] = &[
    "files-errands",
    "files-jobs",
    "subghz",
    "subghz-counts",
    "subghz-decodes-for-program",
    "subghz-finds",
    "subghz-hears",
    "subghz-hears-for-program",
    "subghz-learns",
    "subghz-looks-for-program",
    "subghz-looks-inside",
    "subghz-makes-for-program",
    "subghz-names",
    "subghz-names-recording",
    "subghz-opens",
    "subghz-sends-for-program",
    "subghz-sets",
    "subghz-teaches",
    "subghz-tells",
    "update",
];

pub fn is_still_too_large(name: &str) -> bool {
    STILL_TOO_LARGE.contains(&name)
}

pub fn kind_of(name: &str) -> Kind {
    PLANNED.iter().find(|(planned, _)| *planned == name).map_or(Kind::Any, |(_, kind)| *kind)
}
