// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::Text;
use oxiflipper_ports::User;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_u2f::{Question, Site};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    /// Is the key on the cable, for as long as it is wanted. It looks for the cable, the card and the key first, and says
    /// with [`Found::Open`] when all of them are there. A signature is only made with a yes to the question that it told:
    /// see [`Asking`](oxiflipper_ports::Asking).
    Serve {
        /// Takes the cable from whoever uses it. The person said so on the screen that names them.
        insists: bool,
    },
    /// Makes the key.
    Make {
        /// In the place of the one that is on the card, which gets another name.
        instead: bool,
    },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Serve { .. } => Effect::Listens,
            Self::Make { .. } => Effect::Changes,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Serve { .. } => "login.serve",
            Self::Make { .. } => "login.make",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Found {
    /// The cable is in use, by what the person knows under this name. The work is over.
    Taken(User),
    /// There is no key on the card yet. The work is over.
    NoKey,
    /// The work is over.
    Broken(Broken),
    /// With [`CardTrouble::is_waited_for`] the work goes on by itself once there is a card. Otherwise it is over.
    Card(CardTrouble),
    /// The key is there. It comes first, and again with another card.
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Broken {
    Damaged,
    /// Another device closed it, and it works there.
    OtherDevice,
    /// Its counter is at the end.
    UsedUp,
    /// The chip gave an error.
    Chip,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardTrouble {
    /// There was none from the start.
    Missing,
    /// It was there.
    Gone,
    Bad,
    Full,
    /// Nothing can be saved on it.
    Locked,
}

impl CardTrouble {
    /// Whether the next card brings the key back with no key pressed.
    pub const fn is_waited_for(self) -> bool {
        matches!(self, Self::Missing | Self::Gone)
    }
}

/// Which certificate a new key gets.
#[derive(Clone, PartialEq, Eq, Debug)]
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
