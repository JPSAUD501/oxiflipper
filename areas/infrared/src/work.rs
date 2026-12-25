// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, as values. [`run`](crate::run) does it.

use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Error, Place};
use oxiflipper_infrared::Message;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{Both, Choice};

use crate::{
    Heard,
    keys::{Learned, State},
};

/// The longest name of a button that a program can ask for, in bytes.
pub(crate) const NAME: usize = 32;

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Finds the buttons of a remote, and gives each one as [`Found::Key`]. Those of a library are [`Found::Group`]s.
    Open {
        path: Line,
    },
    /// What one signal of a remote is: [`Found::Looks`].
    Look {
        path: Line,
        place: Place,
    },
    /// Gives each signal that it hears, also when the same one comes again.
    /// While the session is the same, what no protocol knows adds up in [`Held`](crate::Held).
    Learn {
        hear_as: HearAs,
        session: u8,
    },
    /// It says after each time how many there were.
    Send {
        what: What,
        how: How,
        from: Through,
    },
    /// Sends each signal of a library with this name once, from this number on. The first one is 1.
    Try {
        path: Line,
        name: Line,
        number: u32,
        from: Through,
    },
    /// Gives each remote that is saved as [`Found::Remote`].
    Remotes,
    /// Saves what was learned: a new remote with this name, or in the remote at this path.
    Save {
        to: To,
        learned: Learned,
    },
    /// A new remote with the signal of a library that worked, and the others of the same device.
    Collect {
        path: Line,
        name: Line,
        number: u32,
        to: Line,
    },
    Edit {
        path: Line,
        edit: Edit,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum To {
    /// When it is taken, nothing is saved, and a free one comes as [`Found::Free`].
    New(Line),
    Path(Line),
}

/// What changes in the file of a remote. All else stays as it is, letter by letter.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
pub enum Edit {
    Rename {
        at: usize,
        name: Line,
    },
    Delete {
        at: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
    /// Only of a signal that no protocol knows. Nobody hears which carrier it had, so the one it has is a guess.
    Carrier {
        at: usize,
        frequency: u32,
    },
}

/// A signal, and where it is.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum What {
    Saved {
        path: Line,
        place: Place,
    },
    /// The first one with this name. Without a name it is the only one there.
    Named {
        path: Line,
        name: Text<NAME>,
    },
    /// The one of a library that a [`Work::Try`] sent with this number.
    Numbered {
        path: Line,
        name: Line,
        number: u32,
    },
    /// [`Held`](crate::Held) has it.
    Learned(Heard),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// For as long as the key is down, and at least once.
    Held,
    Times(u32),
}

/// Where the light goes out. Whoever has the lights chooses the one that a work says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Through {
    Inside,
    /// A module on pin 2, with or without 5 V on pin 1 while it sends.
    Pin2 {
        is_powered: bool,
    },
    /// The module when there is one, with its 5 V, and if not the light inside.
    Automatic,
}

/// What becomes of a signal that is heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HearAs {
    /// By its protocol, or as it was heard when none knows it.
    Automatic,
    Known,
    Raw,
}

impl Choice for HearAs {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Known, Self::Raw];

    fn key(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Known => "known",
            Self::Raw => "raw",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Automatic => Both("Automatic", "Automático"),
            Self::Known => Both("Known only", "Conhecidos"),
            Self::Raw => Both("As heard", "Como veio"),
        }
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Open { .. } | Self::Look { .. } | Self::Remotes => Effect::Reads,
            Self::Learn { .. } => Effect::Listens,
            Self::Save { .. } | Self::Collect { .. } => Effect::Changes,
            Self::Edit { .. } => Effect::Replaces,
            Self::Send { .. } | Self::Try { .. } => Effect::Sends,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Open { .. } => "infrared.open",
            Self::Look { .. } => "infrared.look",
            Self::Remotes => "infrared.remotes",
            Self::Learn { .. } => "infrared.learn",
            Self::Save { .. } | Self::Collect { .. } => "infrared.save",
            Self::Edit { .. } => "infrared.edit",
            Self::Send { .. } => "infrared.send",
            Self::Try { .. } => "infrared.try",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Found {
    Key {
        name: Line,
        place: Place,
        state: State,
    },
    /// The file is a library, and has so many signals with this name.
    Group {
        name: Line,
        count: u32,
    },
    Looks(Looks),
    /// The name of a remote that is saved, without its folder and its type.
    Remote(Line),
    /// The name that was wanted has another remote. This one is free.
    Free(Line),
    Heard(Heard),
    /// It had more lengths than any signal may have, as when somebody holds the button.
    TooLong,
    /// There is no room for another one that no protocol knows.
    Full,
    /// It came faster than it could be read.
    Missed,
    /// No protocol knows it, and only those were wanted.
    Unknown,
    /// Why the work is about to fail.
    Trouble(Trouble),
}

/// What a signal is, to be read by a person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Looks {
    Known(Message),
    Raw { frequency: u32, lengths: u16 },
    Broken(Trouble),
}

/// Why something did not work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trouble {
    pub reason: Reason,
    /// The line of the file, when it is to blame.
    pub line: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    NoCard,
    /// The card is there, and does not answer as it should.
    NotRead,
    Full,
    NotInfrared,
    Newer,
    Damaged,
    /// Its protocol has no room for such an address or command.
    NotSendable,
    TooLong,
    Gone,
    /// The signal came apart on its way out.
    Late,
    /// Nobody said why.
    Unsaid,
}

impl Reason {
    pub const fn code(self) -> ProblemCode {
        match self {
            Self::NoCard => ProblemCode::NoCard,
            Self::NotRead | Self::Late | Self::Unsaid => ProblemCode::Failed,
            Self::Full => ProblemCode::Full,
            Self::NotInfrared | Self::Newer => ProblemCode::Unsupported,
            Self::Damaged | Self::NotSendable | Self::TooLong => ProblemCode::Invalid,
            Self::Gone => ProblemCode::NotFound,
        }
    }

    /// For a work that ended and did not say why.
    pub const fn of(code: ProblemCode) -> Self {
        match code {
            ProblemCode::NoCard => Self::NoCard,
            ProblemCode::Full => Self::Full,
            ProblemCode::Unsupported => Self::NotInfrared,
            ProblemCode::Invalid => Self::Damaged,
            ProblemCode::NotFound => Self::Gone,
            _ => Self::Unsaid,
        }
    }
}

impl From<Reason> for Trouble {
    fn from(reason: Reason) -> Self {
        Self { reason, line: None }
    }
}

/// What is wrong with a signal.
impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        use oxiflipper_files::Fault;
        let reason = match error.fault {
            Fault::OtherKind => Reason::NotInfrared,
            Fault::OtherVersion(_) => Reason::Newer,
            Fault::OutOfRange => Reason::NotSendable,
            Fault::TooMany => Reason::TooLong,
            _ => Reason::Damaged,
        };
        Self { reason, line: Some(error.line) }
    }
}
