// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what they hear of it.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Deed, DeedState, LinkWay, PEER_NAME, Peer, PeerKind, Stack, Which};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::Needs;

use crate::When;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one at a time, and there is no heap to put the name in")]
pub enum Work {
    /// Gives the [`Found::Stack`], each one that was let in as [`Found::Thing`], and then [`Found::Things`]. It gives all of
    /// them again whenever that is something else, and does not end by itself.
    Look,
    /// Gives only the [`Found::Stack`].
    Stack,
    /// Gives some of them from this one on, and then how many there are.
    Record {
        of: Text<PEER_NAME>,
        first: u16,
    },
    Forget(Which),
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look | Self::Stack | Self::Record { .. } => Effect::Reads,
            Self::Forget(_) => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Look | Self::Stack | Self::Record { .. } | Self::Forget(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look => "connection.list",
            Self::Stack => "connection.radio",
            Self::Record { .. } => "connection.record",
            Self::Forget(_) => "connection.forget",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Stack(Stack),
    /// Counted from the first one that was let in.
    Thing {
        at: usize,
        thing: Thing,
    },
    /// These were all, so what was there before and did not come again is gone.
    Things(usize),
    /// How many things programs did.
    Count(u16),
    Did(Did),
}

/// Somebody who was let in.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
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
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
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
