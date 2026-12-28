// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_badusb::{Doubt, Fault, Identity, Length, Problem, Trouble};
use oxiflipper_design::{Line, Text};
use oxiflipper_hid::Name;
use oxiflipper_protocol::oxi::{BadusbTrouble, BadusbTroubleKind as Kind, Effect};
use oxiflipper_ui::{Needs, Stays};

use crate::{
    keyboards::LayoutName,
    options::{Mine, Way},
};

/// How many places of a script are kept that a person should know of.
pub const TROUBLES: usize = 50;

/// How many of them a program gets.
pub const TOLD: usize = 16;

/// How much of a script comes at once.
pub const PIECE: usize = 128;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the order in")]
pub enum Work {
    /// Says which folders have scripts.
    Look,
    /// Takes all that is in the old folder to the one of today.
    Move,
    /// Keeps a keyboard for one script alone. Without a name it is as usual again.
    Assign {
        path: Line,
        layout: LayoutName,
    },
    /// Gives the first part of a script, what is wrong in it, and at last [`Found::Checked`].
    Open {
        what: What,
        keys: Keys,
    },
    /// Gives the part from here on.
    Read {
        what: What,
        from: u32,
    },
    /// Finds the keyboards on the card.
    Layouts,
    /// Gives numbers that nobody can guess.
    Shuffle,
    Type(Order),
}

/// Where a script is.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum What {
    /// The path, in [`FOLDER`](crate::FOLDER) or in the [old one](crate::OLD_FOLDER).
    File(Line),
    /// It is here, whole.
    Text(Line),
}

impl Default for What {
    fn default() -> Self {
        Self::Text(Line::default())
    }
}

/// Which keyboard the computer has. The first one that is said counts: by hand, the one that is kept for this script
/// alone, the one that the script says, and the usual one.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Keys {
    pub by_hand: LayoutName,
    pub usual: LayoutName,
}

/// To type a script.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Order {
    pub what: What,
    pub keys: Keys,
    /// The one that the script asks for, or the usual one, when nobody said.
    pub way: Option<Way>,
    pub mine: Mine,
    /// The person wants it although something else uses the cable or the radio.
    pub takes_over: bool,
    /// Also when a line will stop it.
    pub anyway: bool,
    pub begins: Begins,
    /// Each time that the person goes on is another work.
    pub turn: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Begins {
    Start,
    /// Where it was paused.
    Pause,
    /// The same, and the person pressed the key that the script waits for.
    Key,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look | Self::Open { .. } | Self::Read { .. } | Self::Layouts | Self::Shuffle => Effect::Reads,
            Self::Move | Self::Assign { .. } => Effect::Changes,
            Self::Type(_) => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Look
            | Self::Move
            | Self::Assign { .. }
            | Self::Open { .. }
            | Self::Read { .. }
            | Self::Layouts
            | Self::Shuffle
            | Self::Type(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look => "badusb.look",
            Self::Move => "badusb.move",
            Self::Assign { .. } => "badusb.assign",
            Self::Open { .. } => "badusb.open",
            Self::Read { .. } => "badusb.read",
            Self::Layouts => "badusb.layouts",
            Self::Shuffle => "badusb.shuffle",
            Self::Type(_) => "badusb.type",
        }
    }

    /// The key that a script waits for is part of the same work, so what a program asked for goes on to its end.
    fn becomes(&self, next: &Self) -> bool {
        let (Self::Type(now), Self::Type(next)) = (self, next) else { return false };
        next.begins == Begins::Key && Order { begins: now.begins, turn: now.turn, ..next.clone() } == *now
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Folders(Folders),
    /// So many scripts got a number, because there was one with that name.
    Moved {
        renamed: u32,
    },
    /// This one is kept for the script now.
    Kept(LayoutName),
    /// A piece of the script. The bytes after its length are nothing.
    Piece {
        at: u32,
        bytes: [u8; PIECE],
        length: usize,
    },
    /// The first [`TROUBLES`] ones, and then the first that stops the script when it is none of those.
    Trouble(BadusbTrouble),
    Checked(Checked),
    Layout {
        name: LayoutName,
        is_whole: bool,
    },
    Random([u8; 6]),
    /// The name to look for on the computer.
    Called(Name<19>),
    State(State),
    /// Comes last, and says more than how the work ended.
    Ended(End),
}

/// Whether there are scripts, here and in the folder that BadKB had.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Folders {
    pub has_scripts: bool,
    pub has_old: bool,
}

/// What there is to know about a script before it runs.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Checked {
    /// In bytes.
    pub size: u32,
    pub lines: u32,
    pub length: Length,
    pub can_finish: bool,
    /// It waits for a key of the person somewhere, so nobody knows how long it takes.
    pub awaits_person: bool,
    /// The first line that stops it. There is none when it can finish.
    pub stops_at: u32,
    /// Of the troubles, all of them.
    pub count: u32,
    pub identity: Option<Identity>,
    /// The one that it is typed with.
    pub layout: LayoutName,
    /// The one that is kept for this script alone, if there is one.
    pub own: LayoutName,
    /// This one should be [`Self::layout`], and cannot.
    pub gone: Option<Gone>,
    /// Letters of ASCII that this keyboard does not have.
    pub missing: Letters,
    /// Letters that no layout has.
    pub never: Letters,
}

impl Checked {
    /// The name that the script gives the device, as the computer sees it.
    pub fn shown_as(&self) -> &str {
        match &self.identity {
            Some(Identity::Usb(usb)) => usb.name.as_str(),
            Some(Identity::Bluetooth { name, .. }) => name.as_str(),
            None => "",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Gone {
    pub name: LayoutName,
    /// It was kept for this script, and is not the usual one.
    pub is_own: bool,
    pub why: Without,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Without {
    NotThere,
    Damaged,
}

/// Some letters, each once, and in how many lines they are.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Letters {
    pub all: Text<16>,
    pub lines: u32,
}

impl Letters {
    pub fn push(&mut self, letter: char) {
        self.lines += 1;
        if !self.all.as_str().contains(letter) {
            self.all.push(letter);
        }
    }
}

/// How long a letter takes, in thousandths of a second. By cable a computer asks for a report each millisecond, and by
/// Bluetooth each 15 or so. Both are **Assumed**: the bar only has to be about right.
const fn stroke(way: Way) -> u64 {
    match way {
        Way::Cable => 4,
        Way::Bluetooth => 30,
    }
}

/// All of a script, in milliseconds.
pub fn duration(length: Length, way: Way) -> u64 {
    length.waits_ms.saturating_add(length.strokes.saturating_mul(stroke(way)))
}

/// Where a script is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct State {
    pub line: u32,
    /// For how long it types, without the pauses.
    pub seconds: u32,
    pub doing: Doing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Doing {
    /// There is no computer.
    AwaitsComputer,
    /// It is there, and has to see the keyboard first.
    #[default]
    Starts,
    Types,
    /// The script waits this many seconds more.
    Waits(u32),
    AwaitsKey,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum End {
    Done,
    /// This line stopped it.
    Trouble(BadusbTrouble),
    /// The computer went away.
    Lost,
    /// The card went away, or the file cannot be read.
    Unreadable,
    /// Something else has the cable or the radio.
    InUse(Text<32>),
    /// The radio did not start.
    NotStarted,
    NobodyCame,
    /// The file is another one since it was paused.
    Changed,
}

/// As a program reads it, which is all that a screen needs, too.
pub fn told(Problem { place, what }: Problem) -> BadusbTrouble {
    let (kind, letter) = match what {
        Trouble::Fault(fault) => match fault {
            Fault::Unknown => (Kind::Unknown, None),
            Fault::LineTooLong => (Kind::LineTooLong, None),
            Fault::MissingValue => (Kind::MissingValue, None),
            Fault::NotANumber => (Kind::NotANumber, None),
            Fault::NumberTooBig => (Kind::NumberTooBig, None),
            Fault::NoKey(letter) => (Kind::NoKey, Some(letter)),
            Fault::TooManyKeys => (Kind::TooManyKeys, None),
        },
        Trouble::Doubt(doubt) => match doubt {
            Doubt::MoreText => (Kind::MoreText, None),
            Doubt::NothingToType => (Kind::NothingToType, None),
            Doubt::NotTyped(letter) => (Kind::NotTyped, Some(letter)),
            Doubt::SpacesAtEnd => (Kind::SpacesAtEnd, None),
            Doubt::NotHeld => (Kind::NotHeld, None),
            Doubt::NothingToRepeat => (Kind::NothingToRepeat, None),
            Doubt::IdentityTooLate => (Kind::IdentityTooLate, None),
            Doubt::IdentityNotUnderstood => (Kind::IdentityNotUnderstood, None),
            Doubt::NameCut => (Kind::NameCut, None),
        },
    };
    BadusbTrouble { line: place.line, offset: place.offset, kind, letter: letter.map_or(0, u32::from) }
}

pub fn is_fault(trouble: &BadusbTrouble) -> bool {
    matches!(
        trouble.kind,
        Kind::Unknown
            | Kind::LineTooLong
            | Kind::MissingValue
            | Kind::NotANumber
            | Kind::NumberTooBig
            | Kind::NoKey
            | Kind::TooManyKeys
    )
}
