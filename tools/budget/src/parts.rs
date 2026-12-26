// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that come from the card, and how large each may be. A part is a group of screens with their
//! work, and one program in `firmware/modules`.
//!
//! The arena is to have 136 KB. With a program connected, the session takes 16,794 bytes of them, the room of Home 5,148,
//! the room of the area that is open 9,216, and its job 10,240. The 97,866 that are left are for the code of one part,
//! with its tables and its data. What a part asks for while it runs, such as the workspace of an update, is not in the
//! program and not counted.
//!
//! Today `firmware/memory.x` gives it 124 KB, because what is always there needs the rest. Until that is smaller, a part of
//! more than 85,578 bytes only fits while no program is connected.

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
    /// In bytes of memory.
    pub const fn most(self) -> u64 {
        match self {
            Self::Any => 96_000,
            Self::Hears125 => 93_000,
            Self::Errand => 88_000,
            Self::BesideScript => 10_240,
        }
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

pub fn kind_of(name: &str) -> Kind {
    PLANNED.iter().find(|(planned, _)| *planned == name).map_or(Kind::Any, |(_, kind)| *kind)
}
