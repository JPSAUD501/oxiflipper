// SPDX-License-Identifier: GPL-3.0-only

//! The programs that were let in for good, as the device keeps them over a restart and as the person sees them.

use core::array;

use oxiflipper_design::Text;
use oxiflipper_link::{Link, MOST_PAIRINGS, Pairing, Program, Token};
use oxiflipper_ports::{LinkWay, Peer, PeerKind};
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_storage::Stamp;

const NAME: usize = 32;
/// The name with zeros after it, the secret, and when it was here last.
const ONE: usize = NAME + size_of::<Token>() + 7;
/// The number of the computer that was allowed until its cable comes out. It is always the same one, and those of the
/// pairings come after it.
const CABLE: u32 = 1;

/// The names and the secrets are in the link only. Each program has the place here that its pairing has there.
pub struct Known {
    all: [Option<One>; MOST_PAIRINGS],
    /// Whether whoever cannot say who it is may act at the cable, and whether it is there.
    cable: Option<bool>,
    changes: u32,
}

#[derive(Clone, Copy)]
struct One {
    /// Of its pairing. No other one has it while the device is on.
    number: u32,
    way: LinkWay,
    is_here: bool,
    seen: Stamp,
    /// The same, as it is kept.
    kept: Stamp,
}

impl Known {
    /// How long it is as it is kept.
    pub const LONGEST: usize = ONE * MOST_PAIRINGS;

    /// The pairings that were kept, for the link. Without any, or with something else, nobody was let in.
    pub fn pairings(kept: Option<&[u8]>) -> [Option<Pairing>; MOST_PAIRINGS] {
        array::from_fn(|place| Some(one(kept, place)?.0))
    }

    /// When each of them was here last. The link has the [pairings](Self::pairings) of the same already.
    pub fn read<const N: usize>(kept: Option<&[u8]>, link: &Link<'_, N>) -> Self {
        let all = array::from_fn(|place| {
            let (number, (_, seen)) = (link.pairing_number(place)?, one(kept, place)?);
            Some(One { number, way: LinkWay::Cable, is_here: false, seen, kept: seen })
        });
        Self { all, cable: None, changes: 1 }
    }

    /// Takes over how it is in the link now. True when it is to be kept again: somebody was let in or forgotten, or was here
    /// in another hour than the one that is kept, as a program can come many times in a day.
    pub fn follow<const N: usize>(&mut self, link: &Link<'_, N>, now: Stamp) -> bool {
        let mut has_changed = false;
        let cable = link.is_allowed(ActorWay::Usb).then(|| link.is_connected(ActorWay::Usb));
        let mut looks_other = core::mem::replace(&mut self.cable, cable) != cable;
        for (place, known) in self.all.iter_mut().enumerate() {
            let Some(number) = link.pairing_number(place) else {
                has_changed |= known.take().is_some();
                continue;
            };
            let way = link.way_of(place);
            if known.is_none_or(|known| known.number != number) {
                *known = Some(One { number, way: LinkWay::Cable, is_here: false, seen: now, kept: now });
                has_changed = true;
            }
            let Some(known) = known else { continue };
            if known.is_here || way.is_some() {
                known.seen = now;
            }
            looks_other |= known.is_here != way.is_some();
            known.is_here = way.is_some();
            if let Some(way) = way {
                known.way = if way == ActorWay::Bluetooth { LinkWay::Bluetooth } else { LinkWay::Cable };
            }
            let hour = |at: Stamp| (at.year, at.month, at.day, at.hour);
            has_changed |= hour(known.seen) != hour(known.kept);
        }
        if looks_other || has_changed {
            self.changes = self.changes.checked_add(1).unwrap_or(1);
        }
        has_changed
    }

    /// How many times somebody was let in, came, left or was forgotten, from 1 on.
    pub const fn changes(&self) -> u32 {
        self.changes
    }

    /// All of it, to be kept.
    pub fn write<const N: usize>(&mut self, link: &Link<'_, N>) -> [u8; Self::LONGEST] {
        let mut all = [0; Self::LONGEST];
        let places = self.all.iter_mut().zip(link.pairings());
        for ((known, pairing), bytes) in places.zip(all.as_chunks_mut::<ONE>().0) {
            let (Some(One { seen, kept, .. }), Some(Pairing { program, token })) = (known, pairing) else { continue };
            *kept = *seen;
            let (name, rest) = bytes.split_at_mut(NAME);
            let program = program.as_str().as_bytes();
            name[..program.len()].copy_from_slice(program);
            let (secret, at) = rest.split_at_mut(token.len());
            secret.copy_from_slice(token);
            at[..2].copy_from_slice(&seen.year.to_le_bytes());
            at[2..].copy_from_slice(&[seen.month, seen.day, seen.hour, seen.minute, seen.second]);
        }
        all
    }

    /// One of them, in the order of their places.
    pub fn peer<const N: usize>(&self, link: &Link<'_, N>, at: usize) -> Option<Peer> {
        let (One { number, way, is_here, seen, .. }, pairing) = self.both(link).nth(at)?;
        let name = Text::of(pairing.program.as_str());
        Some(Peer { id: CABLE + number, name, kind: PeerKind::Program, way: *way, is_here: *is_here, seen: *seen })
    }

    fn both<'a, const N: usize>(&'a self, link: &'a Link<'_, N>) -> impl Iterator<Item = (&'a One, &'a Pairing)> {
        self.all.iter().zip(link.pairings()).filter_map(|(known, pairing)| known.as_ref().zip(pairing.as_ref()))
    }

    /// Whoever is at the cable and cannot say who it is, once the person allowed it.
    pub fn at_the_cable(&self, now: Stamp) -> Option<Peer> {
        self.cable.map(|is_here| Peer {
            id: CABLE,
            name: Text::default(),
            kind: PeerKind::Computer,
            way: LinkWay::Cable,
            is_here,
            seen: now,
        })
    }

    /// Ends what lets this one in, or all of them. False when there is no such one.
    pub fn forget<const N: usize>(&self, link: &mut Link<'_, N>, id: Option<u32>) -> bool {
        let is_cable = id.is_none_or(|id| id == CABLE);
        if is_cable {
            link.disallow(ActorWay::Usb);
        }
        let mut has_found = is_cable;
        for (place, known) in self.all.iter().enumerate() {
            let is_it = known.is_some_and(|known| id.is_none_or(|id| id == CABLE + known.number));
            if is_it && let Some(Pairing { program, .. }) = link.pairings()[place] {
                link.forget(&program);
                has_found = true;
            }
        }
        has_found
    }
}

fn one(kept: Option<&[u8]>, place: usize) -> Option<(Pairing, Stamp)> {
    let bytes = kept.filter(|kept| kept.len() == Known::LONGEST)?.as_chunks::<ONE>().0.get(place)?;
    let (name, rest) = bytes.split_at_checked(NAME)?;
    let (token, at) = rest.split_first_chunk::<{ size_of::<Token>() }>()?;
    let length = name.iter().position(|letter| *letter == 0).unwrap_or(NAME);
    let name = str::from_utf8(&name[..length]).ok().filter(|name| !name.is_empty())?;
    let &[low, high, month, day, hour, minute, second] = at else { return None };
    let seen = Stamp { year: u16::from_le_bytes([low, high]), month, day, hour, minute, second };
    Some((Pairing { program: Program::end_of(name), token: *token }, seen))
}
