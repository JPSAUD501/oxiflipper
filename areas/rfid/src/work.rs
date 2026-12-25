// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::{Line, Text};
use oxiflipper_files::Error;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_rfid::{Card, Demodulation, t5577::Password};
use oxiflipper_tags::{Copied, Free, Hearing, Wanted};

/// How to listen for a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Listen {
    /// Both ways, one after the other, until a card begins to answer.
    #[default]
    Turns,
    Only(Demodulation),
}

/// What the device is to be for a reader.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum What {
    Card(Card),
    /// The card of this file, which is given as [`Found::Card`] before it goes out.
    File(Line),
}

/// One of the two files of a recording: a card is heard one way in each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
#[derive(Clone, PartialEq, Eq, Debug, Default)]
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

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Gives the card of a file, or which halves a recording has.
    Open { path: Line },
    /// Finds the name of the country of an animal on the SD card.
    Country { code: u16 },
    /// Listens until there is a card that can be believed.
    Listen { way: Listen },
    /// Says which card is on the back, again and again, and writes nothing.
    Look,
    /// The device is this card, until somebody stops it.
    Use { what: What },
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
    },
    /// Looks for names that nothing has.
    Names { wanted: Wanted },
    /// Makes a file, and never in the place of another one.
    Save { name: Line, card: Card, password: Password },
    /// Changes the card of a file.
    Keep { path: Line, card: Card, password: Password },
    /// Makes a password that no copier knows.
    Suggest,
    /// Tries one password after the other on a card.
    Unlock { there: Option<Card>, typed: Password, last: Password },
    /// Gives the recordings from this one on, as many as a screen has room for.
    Recordings { first: u16 },
    /// Makes both halves of a new recording.
    Record,
    /// Plays a file again and again.
    Send { path: Line },
    /// Looks for a card in both halves of a recording.
    Analyze { recording: Recording },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Open { .. }
            | Self::Country { .. }
            | Self::Names { .. }
            | Self::Suggest
            | Self::Recordings { .. }
            | Self::Analyze { .. } => Effect::Reads,
            Self::Listen { .. } | Self::Look => Effect::Listens,
            Self::Save { .. } | Self::Record => Effect::Changes,
            Self::Keep { .. } => Effect::Replaces,
            Self::Use { .. } | Self::Send { .. } => Effect::Sends,
            Self::Copy { .. } | Self::Unlock { .. } => Effect::WritesTag,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Open { .. } => "rfid.open",
            Self::Country { .. } => "rfid.country",
            Self::Listen { .. } => "rfid.read",
            Self::Look => "rfid.look",
            Self::Use { .. } => "rfid.use",
            Self::Copy { .. } => "rfid.copy",
            Self::Names { .. } => "rfid.names",
            Self::Save { .. } => "rfid.save",
            Self::Keep { .. } => "rfid.edit",
            Self::Suggest => "rfid.suggest",
            Self::Unlock { .. } => "rfid.unlock",
            Self::Recordings { .. } => "rfid.recordings",
            Self::Record => "rfid.record",
            Self::Send { .. } => "rfid.send",
            Self::Analyze { .. } => "rfid.analyze",
        }
    }
}

/// How the passwords ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unlocked {
    /// This one opened it. It has what it had, or it is an empty card now.
    Opened {
        password: u32,
        is_empty: bool,
    },
    NoneThere,
    /// Not the one that the person said yes to. It was left alone.
    Another,
    NoneOpened,
}

#[derive(Clone, PartialEq, Eq, Debug)]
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
    Broken(Error),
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
    /// Something has the name already, and this number makes it free. Nothing was saved.
    Taken(u8),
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
    /// Parts of what is sent were lost, as the SD card is slow.
    Skips,
}
