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
    ("computer", Kind::Any),
    ("diagnostics", Kind::Any),
    ("files", Kind::Any),
    ("files-errands", Kind::Errand),
    ("find", Kind::Any),
    ("ibutton", Kind::Any),
    ("infrared-learn", Kind::Any),
    ("infrared-saved", Kind::Any),
    ("login", Kind::Any),
    ("look", Kind::Any),
    ("mods", Kind::Any),
    ("nfc-card", Kind::Any),
    ("nfc-copy", Kind::Any),
    ("nfc-read", Kind::Any),
    ("nfc-saved", Kind::Any),
    ("pins", Kind::Any),
    ("rfid-read", Kind::Hears125),
    ("rfid-write", Kind::Hears125),
    ("scripts", Kind::Any),
    ("scripts-running", Kind::BesideScript),
    ("subghz-listen", Kind::Any),
    ("subghz-saved", Kind::Any),
    ("subghz-tools", Kind::Any),
    ("update-check", Kind::Any),
    ("update-install", Kind::Any),
];

/// Areas that nobody has cut yet, and that are too large for one part. The device says that there is no room for one that
/// does not open. Whoever cuts one takes its line away, and then its parts are held to what they may take.
const IN_ONE_PIECE: &[&str] = &["badusb", "diagnostics", "files", "pins", "subghz", "update"];

pub fn is_in_one_piece(name: &str) -> bool {
    IN_ONE_PIECE.contains(&name)
}

pub fn kind_of(name: &str) -> Kind {
    PLANNED.iter().find(|(planned, _)| *planned == name).map_or(Kind::Any, |(_, kind)| *kind)
}
