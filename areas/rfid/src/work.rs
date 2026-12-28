// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::{Effect, TagCopyResultEnd};
use oxiflipper_rfid::{Card, Demodulation, Wave, t5577::Password};
use oxiflipper_signal::Carrier;
use oxiflipper_tags::{Chip, Copied, Free, Hearing, Wanted, Wrong};
use oxiflipper_ui::{Needs, NewNames, Stays};

use crate::Draft;

/// What a new recording is called, before the endings of its halves.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Stem {
    New(NewNames),
    /// A program said so, with the folder.
    Given(Line),
}

/// A short run of bytes with no heap, for a number that a program gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Raw {
    bytes: [u8; 16],
    len: u8,
}

impl Raw {
    /// None for more bytes than any card has.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let mut raw = Self::default();
        raw.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        raw.len = bytes.len() as u8;
        Some(raw)
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len.into()).unwrap_or_default()
    }
}

/// How a save answers a name that is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Saved {
    /// The person picks another name on the screen.
    Person,
    /// A program: it gets the next free number, or the save refuses with EXISTS.
    Program { numbered: bool },
}

/// The passwords that an unlock tries before the ones that copiers are known to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct First {
    all: [u32; Self::MOST],
    len: u8,
}

impl First {
    const MOST: usize = 8;

    pub fn of(passwords: impl IntoIterator<Item = u32>) -> Self {
        let mut first = Self::default();
        for password in passwords {
            if let Some(slot) = first.all.get_mut(usize::from(first.len)) {
                *slot = password;
                first.len += 1;
            }
        }
        first
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.all.get(..self.len.into()).unwrap_or_default().iter().copied()
    }
}

/// Which halves of a recording to make.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Ways {
    Both,
    One(Half),
}

impl Ways {
    pub fn halves(self) -> &'static [Half] {
        match self {
            Self::Both => &Half::ALL,
            Self::One(Half::First) => &[Half::First],
            Self::One(Half::Second) => &[Half::Second],
        }
    }
}

/// How to listen for a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Listen {
    /// Both ways, one after the other, until a card begins to answer.
    #[default]
    Turns,
    Only(Demodulation),
}

/// What the device is to be for a reader.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum What {
    Card(Card),
    /// The card of this file, which is given as [`Found::Card`] before it goes out.
    File(Line),
}

/// One of the two files of a recording: a card is heard one way in each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Half {
    First,
    Second,
}

impl Half {
    pub const ALL: [Self; 2] = [Self::First, Self::Second];

    pub const fn demodulation(self) -> Demodulation {
        match self {
            Self::First => Demodulation::Ask,
            Self::Second => Demodulation::Psk,
        }
    }

    /// How the name of its file ends.
    pub const fn end(self) -> &'static str {
        match self {
            Self::First => ".ask.raw",
            Self::Second => ".psk.raw",
        }
    }
}

/// What was recorded of a card that nobody knows.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Recording {
    /// Of both files, without the end of their names.
    pub path: Line,
    /// Which of the halves are there, in the order of [`Half::ALL`].
    pub has: [bool; 2],
}

impl Recording {
    pub fn file(&self, half: Half) -> Line {
        Line::from_format(format_args!("{}{}", self.path.as_str(), half.end()))
    }

    /// Of one of its files.
    pub fn of(path: &str) -> Option<Self> {
        let path = Half::ALL.iter().find_map(|half| path.strip_suffix(half.end()))?;
        Some(Self { path: Line::whole(path)?, has: [false; 2] })
    }

    pub fn half(&self) -> Option<Half> {
        Half::ALL.into_iter().zip(self.has).find_map(|(half, is_there)| is_there.then_some(half))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Gives the card of a file, or which halves a recording has.
    Open { path: Line },
    /// Gives the card that was read and not saved, if there is one.
    Waits,
    /// This one waits now, or none does. The device notes it for itself: nothing that the person saved changes, so
    /// nobody is asked.
    Draft { draft: Option<Draft> },
    /// Says nothing. A program wants the facts of the card in hand, which the area has.
    Tell,
    /// Finds the name of the country of an animal on the SD card.
    Country { code: u16 },
    /// Listens until there is a card that can be believed.
    Listen { way: Listen },
    /// Says which card is on the back, again and again, and writes nothing.
    Look,
    /// The device is this card, until `seconds` pass or somebody stops it. 0 seconds is until it is stopped.
    Use { what: What, seconds: u64 },
    /// Writes one blank, and reads it back.
    Copy {
        card: Card,
        /// What the person saw there and said yes to.
        there: Option<Card>,
        /// The password that the blank has, and the one that it gets.
        old: Password,
        new: Password,
        /// The file that keeps the password, when the card has one.
        path: Option<Line>,
        /// A program copies a saved card by its file: it is read before the blank is written, and its password is the
        /// one the blank has. None when the card is in hand already.
        from: Option<Line>,
    },
    /// Looks for names that nothing has.
    Names { wanted: Wanted },
    /// Makes a file, and never in the place of another one.
    /// The name is a path without its ending when a program gives it.
    Save { name: Line, card: Card, password: Password, by: Saved },
    /// Changes the card of a file.
    Keep { path: Line, card: Card },
    /// A program changes the number of a saved card: it opens the file to learn the kind, builds the new card, and keeps
    /// the other lines. CHANGED when the file is not what was read.
    Edit { path: Line, revision: u32, number: Raw, as_typed: bool },
    /// Makes a password that no copier knows.
    Suggest,
    /// Tries one password after the other on a card: the given ones first, then the known ones when `and_known`.
    Unlock { there: Option<Card>, first: First, and_known: bool },
    /// Gives the recordings from this one on, as many as a screen has room for.
    Recordings { first: u16 },
    /// Makes the halves of a new recording, each of `seconds`.
    Record { stem: Stem, seconds: u64, ways: Ways },
    /// Records one way into this file, in the place of what it had, until somebody stops it. What came until then stays.
    Follow { way: Demodulation, path: Line },
    /// Plays a file again and again, until `seconds` pass or it is stopped. 0 seconds is until it is stopped.
    Send { path: Line, seconds: u64 },
    /// Looks for a card in both halves of a recording.
    Analyze { recording: Recording },
    /// Gives each wave of a file, up to the first card that it takes to know.
    Waves { path: Line },
    /// A program asks for the table of card kinds. The table is a part of the program, so this does nothing.
    Kinds,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Open { .. }
            | Self::Waits
            | Self::Draft { .. }
            | Self::Tell
            | Self::Country { .. }
            | Self::Names { .. }
            | Self::Suggest
            | Self::Recordings { .. }
            | Self::Analyze { .. }
            | Self::Waves { .. }
            | Self::Kinds => Effect::Reads,
            Self::Listen { .. } | Self::Look => Effect::Listens,
            Self::Save { .. } | Self::Record { .. } | Self::Follow { .. } => Effect::Changes,
            Self::Keep { .. } | Self::Edit { .. } => Effect::Replaces,
            Self::Use { .. } | Self::Send { .. } => Effect::Sends,
            Self::Copy { .. } | Self::Unlock { .. } => Effect::WritesTag,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Listen { .. }
            | Self::Look
            | Self::Use { .. }
            | Self::Copy { .. }
            | Self::Unlock { .. }
            | Self::Record { .. }
            | Self::Follow { .. }
            | Self::Send { .. } => Needs::RFID,
            Self::Open { .. }
            | Self::Waits
            | Self::Draft { .. }
            | Self::Tell
            | Self::Country { .. }
            | Self::Names { .. }
            | Self::Save { .. }
            | Self::Keep { .. }
            | Self::Edit { .. }
            | Self::Suggest
            | Self::Recordings { .. }
            | Self::Analyze { .. }
            | Self::Waves { .. }
            | Self::Kinds => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Open { .. } => "rfid.open",
            Self::Waits | Self::Draft { .. } => "rfid.draft",
            Self::Tell => "rfid.facts",
            Self::Country { .. } => "rfid.country",
            Self::Listen { .. } => "rfid.read",
            Self::Look => "rfid.look",
            Self::Use { .. } => "rfid.use",
            Self::Copy { .. } => "rfid.copy",
            Self::Names { .. } => "rfid.names",
            Self::Save { .. } => "rfid.save",
            Self::Keep { .. } | Self::Edit { .. } => "rfid.edit",
            Self::Suggest => "rfid.suggest",
            Self::Unlock { .. } => "rfid.unlock",
            Self::Recordings { .. } => "rfid.recordings",
            Self::Record { .. } | Self::Follow { .. } => "rfid.record",
            Self::Send { .. } => "rfid.send",
            Self::Analyze { .. } | Self::Waves { .. } => "rfid.analyze",
            Self::Kinds => "rfid.kinds",
        }
    }
}

/// How the passwords ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Unlocked {
    /// This one opened it. It has what it had, or it is an empty card now.
    Opened {
        password: u32,
        is_empty: bool,
    },
    /// It answered the direct read before anything was tried, so it already had no password and was left as it is.
    Already,
    NoneThere,
    /// Not the one that the person said yes to. It was left alone.
    Another,
    NoneOpened,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Card {
        card: Card,
        password: Password,
    },
    /// No card is known in it.
    NoCard,
    Recording(Recording),
    /// Why the file does not open, before the work says that it failed.
    Broken(Wrong),
    Country(Text<32>),
    Hearing(Hearing),
    /// What is on the back, or nothing for a while.
    There(Option<Card>),
    /// Whether the field of a reader is felt.
    Reader(bool),
    Copied(Copied),
    /// Another card came before anything was written.
    Another,
    Free(Free),
    /// Something has the name already, and this one is free. Nothing was saved.
    Taken(Line),
    /// Where the new file is.
    Saved(Line),
    Password(u32),
    Unlocked(Unlocked),
    /// How many recordings there are. The rows come before it.
    Count(u16),
    Row {
        at: u16,
        recording: Recording,
    },
    /// Parts of what is sent or followed were lost, as the SD card is slow.
    Skips,
    /// What a blank said before a write, for the program that asked for a copy or an unlock.
    Had(Option<Card>),
    /// How many lines of the password list were no password, and were passed over.
    Passed(u32),
    /// How many waves a recording kept.
    Pulses(u32),
    /// How long a send played, in milliseconds, and how many holes it had.
    Played {
        ms: u32,
        holes: u32,
    },
    /// What an analysis measured.
    Looked(Looked),
    /// The field that a file with pulses is for, once it is clear that it is one.
    Opened(Carrier),
    /// One after the other, and the card that this one was the last of.
    Wave {
        wave: Wave,
        card: Option<Card>,
    },
}

/// What an analysis of a recording measured, for the program that asked for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Looked {
    pub frequency: u32,
    pub duty: u32,
    pub warnings: u32,
    pub high_sum: u32,
    pub period_sum: u32,
    pub waves: u32,
    /// The card that was found, and how many waves came before it was known.
    pub card: Option<Card>,
    pub at: u32,
    /// The file ends in the middle of something, or makes no sense from there on.
    pub is_cut: bool,
}

/// How a write ended, for the program that asked for a copy or an unlock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Written {
    pub end: TagCopyResultEnd,
    pub had: Option<Card>,
    /// For a copy: which chip the blank turned out to be.
    pub blank: Option<Chip>,
    /// The password the copy was locked with, or the one that opened an unlock.
    pub password: Password,
    /// For an unlock: whether the card still says the number it had.
    pub kept_number: bool,
    /// For an unlock: how many password lines were passed over.
    pub skipped: u32,
}

/// What an asked operation measured, kept until the program reads it once the work is over. Each operation fills only
/// its own, from the facts it is told along the way, so a stopped job still has what it got until then.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Done {
    #[default]
    Nothing,
    /// `tag.use`: how often a reader's field came near.
    Used { felt: u32 },
    /// `tag.copy` and `rfid.unlock`.
    Written(Written),
    /// `rfid.record`: the waves that were kept.
    Recorded { pulses: u32 },
    /// `rfid.send`.
    Sent { played: u32, holes: u32 },
    /// `rfid.analyze`.
    Looked(Looked),
}
