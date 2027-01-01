// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_bluetooth::Address;
use oxiflipper_design::Line;
use oxiflipper_findmy::{KeyFault, KeyFileFault, Network, PublicKey, Signal, SignalFault, Tag, TagFault};
pub use oxiflipper_ports::finding::Owner;
use oxiflipper_ports::{Silent, finding::How};
use oxiflipper_protocol::oxi::{Effect, FindNetwork, FindSave, ProblemCode};
use oxiflipper_ui::{Needs, Stays, Wrong as BadAsk, options::Number};

/// All of it is done by the [`Keeper`](crate::Keeper), but for [`Work::Beacon`], which the device does without it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Work {
    /// Says how the beacon is, now and whenever it is another way, for as long as the screen is on: see
    /// [`Watching`](crate::Watching).
    Watch,
    Read {
        path: Line,
    },
    /// Puts this one in the place of the one that is there.
    Save(New),
    /// The beacon itself. It is beside the screen, and goes on for as long as the switch is on: see
    /// [`begin`](crate::begin).
    Beacon {
        every: Number<1, 10>,
        strength: Number<0, 6>,
    },
    /// The same as to read and to save, for a program.
    Put(Put),
    /// The card and the device say the same after it, with no screen: see [`wants_card`](crate::wants_card).
    Agree,
}

/// The finder tag that a program wants there.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Put {
    pub from: Source,
    /// Only counts when what is there does not say it.
    pub network: Option<Network>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Source {
    File(Line),
    Key(PublicKey),
    Signal(Signal),
}

impl Put {
    pub(crate) fn asked(asked: &FindSave<'_>) -> Result<Self, BadAsk> {
        let from = match *asked {
            FindSave { path, address: [], data: [], key: "", .. } if !path.is_empty() => {
                Source::File(Line::whole(path).ok_or(ProblemCode::NotFound)?)
            }
            FindSave { path: "", address: [], data: [], key, .. } => {
                Source::Key(PublicKey::read(key).map_err(|_| BadAsk::value("key"))?)
            }
            FindSave { path: "", address, data, key: "", .. } => {
                let address = Address(address.try_into().map_err(|_| BadAsk::value("address"))?);
                Source::Signal(Signal::new(address, data).ok_or(BadAsk::value("data"))?)
            }
            // A tag is said in one way.
            _ => return Err(BadAsk::value("path")),
        };
        let network = match asked.network {
            FindNetwork::NotSaid => None,
            FindNetwork::Apple => Some(Network::Apple),
            FindNetwork::Samsung => Some(Network::Samsung),
            FindNetwork::Tile => Some(Network::Tile),
        };
        Ok(Self { from, network })
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Watch | Self::Read { .. } | Self::Agree => Effect::Reads,
            Self::Save(_) | Self::Put(_) => Effect::Replaces,
            Self::Beacon { .. } => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Watch | Self::Read { .. } | Self::Save(_) | Self::Put(_) | Self::Beacon { .. } | Self::Agree => {
                Needs::NOTHING
            }
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Watch => "find.watch",
            Self::Read { .. } => "find.open",
            Self::Save(_) | Self::Put(_) => "find.save",
            Self::Beacon { .. } => "find.start",
            Self::Agree => "find.agree",
        }
    }

    fn becomes(&self, next: &Self) -> bool {
        matches!((self, next), (Self::Beacon { .. }, Self::Beacon { .. }))
    }
}

/// A finder tag that can be saved as it is.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum New {
    Tag(Tag),
    /// A file with several keys, which are used one after another.
    Keys {
        path: Line,
        count: u32,
        first: PublicKey,
    },
}

impl New {
    /// The first one, when there are several.
    pub fn tag(&self) -> Tag {
        match self {
            Self::Tag(tag) => *tag,
            Self::Keys { first, .. } => Tag::of_key(first),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Found {
    Standing(Standing),
    New(New),
    /// It does not say whose it is, so the person has to.
    Unsure(Signal),
    /// The file has none, for this reason.
    Wrong(Wrong),
    /// What the card had set, which counts here from now on.
    How(How),
    /// The file that has the one that was there before [`Work::Put`]: see [`answer`](crate::answer).
    Replaced(Line),
}

/// How it is.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Standing {
    /// The one that is sent, or would be.
    pub tag: Option<Tag>,
    /// How many keys it goes through.
    pub keys: u32,
    /// Whose beacon it is, when it is on.
    pub owner: Option<Owner>,
    /// Why nothing goes out, whether it is on or not.
    pub silent: Option<Silent>,
    /// The file that was read last. The list of files opens on it.
    pub file: Line,
}

/// Why there is no finder tag in a file, or in what was typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Wrong {
    DoesNotOpen,
    Format,
    /// The name of the file has no address.
    Name,
    Key,
    /// It is a key, and has this many bytes.
    KeySize(usize),
    Data,
    Size,
}

impl From<KeyFault> for Wrong {
    fn from(fault: KeyFault) -> Self {
        match fault {
            KeyFault::NotBase64 => Self::Key,
            KeyFault::Length(length) => Self::KeySize(length),
        }
    }
}

impl From<KeyFileFault> for Wrong {
    fn from(fault: KeyFileFault) -> Self {
        match fault {
            KeyFileFault::NoKey => Self::Format,
            KeyFileFault::Key { fault, .. } => fault.into(),
        }
    }
}

impl From<SignalFault> for Wrong {
    fn from(fault: SignalFault) -> Self {
        match fault {
            SignalFault::Name => Self::Name,
            SignalFault::NoSignal => Self::Format,
            SignalFault::NotHex => Self::Data,
            SignalFault::TooLong => Self::Size,
        }
    }
}

impl From<TagFault> for Wrong {
    fn from(fault: TagFault) -> Self {
        match fault {
            TagFault::Length { .. } => Self::Size,
            TagFault::Parts => Self::Data,
        }
    }
}

/// What a signal is of, when it says so.
pub(crate) fn sort(signal: Signal) -> Found {
    match signal.network() {
        Some(network) => with(signal, network).map_or_else(Found::Wrong, Found::New),
        // No network has a tag of this size, so there is nothing to ask.
        None if Network::ALL.iter().all(|network| network.length() != signal.data().len()) => Found::Wrong(Wrong::Size),
        None => Found::Unsure(signal),
    }
}

pub(crate) fn with(signal: Signal, network: Network) -> Result<New, Wrong> {
    Ok(New::Tag(signal.tag(network)?))
}
