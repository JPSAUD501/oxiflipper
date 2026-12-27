// SPDX-License-Identifier: GPL-3.0-only

//! What a program can ask of this area that has no screen, or that the person has to say yes to first.

use oxiflipper_design::Text;
use oxiflipper_ports::{LinkWay, Links, Peer, PeerKind, Stack, StackVersion};
use oxiflipper_protocol::oxi::{
    ConnectionForget, ConnectionListResult, ConnectionListResultBluetooth, ConnectionListResultThing,
    ConnectionListResultThingKind, ProblemCode,
};
use oxiflipper_ui::Arrival;

use crate::Coming;

/// How many are in one answer to "connection.list".
const PAGE: usize = 6;

pub(crate) fn version(version: StackVersion) -> Text<24> {
    let StackVersion { major, minor, patch, kind } = version;
    Text::from_format(format_args!("{major}.{minor}.{patch} {}", kind.name()))
}

/// The answer to "connection.list", for as long as `with` takes.
pub fn list<R>(links: &dyn Links, first: u32, with: impl FnOnce(&ConnectionListResult<'_>) -> R) -> R {
    let Stack { found, needed, is_fit } = links.stack();
    let bluetooth = match found {
        None => ConnectionListResultBluetooth::Missing,
        Some(_) if !is_fit => ConnectionListResultBluetooth::Unfit,
        Some(_) => ConnectionListResultBluetooth::Works,
    };
    let first = usize::try_from(first).unwrap_or(usize::MAX);
    let peers: [Option<Peer>; PAGE] = core::array::from_fn(|at| links.peer(first.saturating_add(at)));
    let mut things = [ConnectionListResultThing::default(); PAGE];
    let mut here = 0;
    for (thing, peer) in things.iter_mut().zip(peers.iter().flatten()) {
        *thing = ConnectionListResultThing {
            thing: peer.id,
            name: peer.name.as_str(),
            kind: match peer.kind {
                PeerKind::Program => ConnectionListResultThingKind::Program,
                PeerKind::Phone => ConnectionListResultThingKind::Phone,
                PeerKind::Computer => ConnectionListResultThingKind::Computer,
                PeerKind::Unknown => ConnectionListResultThingKind::Unknown,
            },
            is_by_bluetooth: peer.way == LinkWay::Bluetooth,
            is_here: peer.is_here,
        };
        here += 1;
    }
    let (found, needed) = (found.map(version).unwrap_or_default(), version(needed));
    with(&ConnectionListResult {
        bluetooth,
        found: found.as_str(),
        needed: needed.as_str(),
        things: &things[..here],
        count: count(links),
    })
}

fn count(links: &dyn Links) -> u32 {
    (0..).take_while(|at| links.peer(*at).is_some()).count() as u32
}

/// What the person is asked when the program `who` wants "connection.forget". The yes to it, given to
/// [`Shell::ask`](oxiflipper_ui::Shell::ask) with the same request, opens the screen that does it.
pub fn question(request: &ConnectionForget<'_>, who: &str, links: &dyn Links) -> Result<Arrival, ProblemCode> {
    let coming = match *request {
        ConnectionForget { thing: 0, name: "", all: true } => {
            let count = count(links);
            if count == 0 {
                return Err(ProblemCode::NotFound);
            }
            Coming::ForgetAll { by: who, count }
        }
        ConnectionForget { all: true, .. } | ConnectionForget { thing: 0, .. } => return Err(ProblemCode::Invalid),
        ConnectionForget { thing, name, all: false } => {
            let mut peers = (0..).map_while(|at| links.peer(at));
            peers.find(|peer| peer.id == thing && peer.name.as_str() == name).ok_or(ProblemCode::NotFound)?;
            Coming::Forget { by: who, name }
        }
    };
    coming.arrival().ok_or(ProblemCode::Invalid)
}
