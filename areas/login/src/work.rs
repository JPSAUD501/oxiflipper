// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::Text;
use oxiflipper_ports::User;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_u2f::{Question, Site, Start};
use oxiflipper_ui::{Needs, Stays};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Is the key on the cable, for as long as it is wanted. It looks for the cable, the card and the key first, and says
    /// with [`Found::Open`] when all of them are there. A signature is only made with a yes to the question that it told:
    /// see [`Asking`](oxiflipper_ports::Asking).
    Serve {
        /// Takes the cable from whoever uses it. The person said so on the screen that names them.
        insists: bool,
    },
    /// Makes the key, or what it needs to go on. What it takes the place of gets another name.
    Make { start: Start },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Serve { .. } => Effect::Listens,
            Self::Make { .. } => Effect::Changes,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Serve { .. } | Self::Make { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Serve { .. } => "login.serve",
            Self::Make { .. } => "login.make",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Found {
    /// The cable is in use, by what the person knows under this name. The work is over.
    Taken(User),
    /// There is no key on the card yet. The work is over.
    NoKey,
    /// The work is over.
    Broken(Broken),
    /// The card is in the way. The work is over.
    Card(ProblemCode),
    /// The key is there. It comes first, and again when another card is in at once.
    Open {
        logins: u32,
        certificate: Certificate,
        /// Whether there is a computer.
        is_here: bool,
    },
    /// A computer came, or went away.
    Here(bool),
    /// A program wants the person to see which key this is.
    Called,
    /// A site waits for the person. It takes the place of the question before.
    Asks(Question),
    /// Nobody asks any more.
    Expired,
    /// The answer to what the person allowed is at the computer.
    Done { question: Question, logins: u32 },
    /// This site got a signature that nobody agreed to, which says so.
    SignedAlone { site: Site, logins: u32 },
}

/// Why there is no key to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Broken {
    Damaged,
    /// Only the file with its count does not open, and its logins can go on.
    Count,
    /// Another device closed it, and it works there.
    OtherDevice,
    /// Its counter is at the end.
    UsedUp,
    /// The chip gave an error.
    Chip,
}

/// Which certificate a new key gets.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Certificate {
    Own,
    Card {
        name: Text<48>,
        /// The last day that it is good for: the year, the month and the day. There is none when it does not say it.
        until: Option<(u16, u8, u8)>,
    },
    /// The one on the card cannot be used, so it goes on as with its own.
    Broken,
}
