// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what they hear of it.

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Deed, DeedState, LinkWay, PEER_NAME, Peer, PeerKind, Stack, Which};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::Stamp;

use crate::When;

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is one at a time, and there is no heap to put the name in")]
pub enum Work {
    /// Gives the [`Found::Stack`], and each one that was let in as [`Found::Thing`].
    Look,
    /// Gives only the [`Found::Stack`].
    Stack,
    /// Gives how many there are, and then [`WINDOW`] of them from this one on.
    Record {
        of: Text<PEER_NAME>,
        first: u16,
    },
    Forget(Which),
    /// Stops whoever has what the person wants to use.
    Free {
        who: Line,
    },
}

/// How many things that programs did are at hand at once. It is as many as an area has room for, and more than any
/// display shows.
pub const WINDOW: u16 = 24;

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look | Self::Stack | Self::Record { .. } => Effect::Reads,
            Self::Forget(_) => Effect::Replaces,
            Self::Free { .. } => Effect::Changes,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look => "connection.list",
            Self::Stack => "connection.radio",
            Self::Record { .. } => "connection.record",
            Self::Forget(_) => "connection.forget",
            Self::Free { .. } => "connection.free",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Stack(Stack),
    Thing(Thing),
    /// How many things programs did.
    Count(u16),
    Did(Did),
}

/// Somebody who was let in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Thing {
    pub id: u32,
    pub name: Text<PEER_NAME>,
    pub kind: PeerKind,
    pub way: LinkWay,
    pub is_here: bool,
    pub seen: When,
}

impl Thing {
    pub fn new(peer: Peer, now: Stamp) -> Self {
        let Peer { id, name, kind, way, is_here, seen } = peer;
        Self { id, name, kind, way, is_here, seen: When::new(seen, now) }
    }
}

/// Something that a program did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Did {
    /// The last one is 0.
    pub at: u16,
    pub who: Text<PEER_NAME>,
    pub operation: Text<32>,
    /// As the person knows it: "Gate", and not where it is.
    pub thing: Text<40>,
    pub times: u32,
    pub when: When,
    pub state: DeedState,
}

impl Did {
    pub fn new(at: u16, deed: Deed, now: Stamp) -> Self {
        let Deed { who, operation, target, times, at: moment, state } = deed;
        let name = target.as_str().rsplit('/').next().unwrap_or_default();
        let name = name.rsplit_once('.').map_or(name, |(stem, _)| if stem.is_empty() { name } else { stem });
        Self { at, who, operation, thing: Text::of(name), times, when: When::new(moment, now), state }
    }
}
