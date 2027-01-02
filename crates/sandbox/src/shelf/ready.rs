// SPDX-License-Identifier: GPL-3.0-only

//! What is read of a mod before it opens.

use core::{alloc::Layout, ops::ControlFlow};

use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::{Line, Text};
use oxiflipper_kit::Family;
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    PlainFiles,
    mods::{Key, Refusal, Trouble},
};
use oxiflipper_stays::Stays;

use super::{
    Errand,
    file::Stored,
    grants::{HomeName, Known},
    index::{List, path_of},
    old, path,
};
use crate::{
    package::{Allowed, Package},
    shipped::Shelf,
};

/// A mod that the person allowed.
#[derive(Stays)]
pub struct Ready {
    /// Its place in the list, when that is how it was found.
    pub(super) at: u16,
    pub(super) id: Text<32>,
    pub(super) path: Line,
    pub(super) folder: HomeName,
    pub(super) allowed: Allowed,
    pub(super) memory: Layout,
    pub(super) shelf: Option<Shelf>,
}

impl Ready {
    const EMPTY: Self = Self {
        at: 0,
        id: Text::EMPTY,
        path: Line::EMPTY,
        folder: HomeName::EMPTY,
        allowed: Allowed::NOTHING,
        memory: Layout::new::<()>(),
        shelf: None,
    };
}

impl Errand<'_> {
    /// Everything that it takes to open this one, which has this place in the list. On an error it does not open, whatever is
    /// known of it then.
    #[inline(never)]
    pub(super) fn ready(&mut self, files: PlainFiles<'_>, count: u16, at: u16, key: &Key) -> Result<(), Trouble> {
        let Key::Mod(id) = key else { return Err(Trouble::Refused(Refusal::Missing)) };
        // It is large, so it is made where it stays.
        let ready = self.ready.insert(Ready::EMPTY);
        ready.at = at;
        ready.path = path_of(files, count, key)?;
        let mut stored = Stored::open(files, path(ready.path.as_str())?)?;
        let mut room = [0; LONGEST_CARD];
        let package = Package::look(&mut stored.on(files), &mut room);
        let package = package.as_ref().map_err(|refusal| *refusal)?;
        // The file could be another one since the list was made.
        if package.card.id != id.as_str() {
            return Err(Trouble::NotFound);
        }
        let mut known = Known::default();
        self.grants.find(files, package, &mut known)?;
        ready.id = id.clone();
        ready.allowed = known.allowed().ok_or(Trouble::Unsigned)?;
        ready.folder = known.folder.ok_or(Trouble::Refused(Refusal::Damaged))?;
        (ready.memory, ready.shelf) = (package.memory(), package.shelf());
        Ok(old::take_over(files, &package.card, &ready.folder)?)
    }

    /// The next one that could say something about such a card, in the order of the list, and whether there is one. One that
    /// cannot open is left out, because another one may know it.
    pub(super) fn who_knows(&mut self, files: PlainFiles<'_>, count: u16, protocol: Protocol) -> Result<bool, Trouble> {
        let Some(family) = family(protocol) else { return Ok(false) };
        let (mut list, mut from) = (List::open(files, count)?, self.from);
        loop {
            let mut next = None;
            list.each(from, &mut |at, record| {
                next = record.key().filter(|_| record.explains().has(family)).map(|key| (at, key));
                Ok(if next.is_some() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) })
            })?;
            let Some((at, key)) = next else { return Ok(false) };
            match self.ready(files, count, at, &key) {
                Ok(()) => return Ok(true),
                Err(Trouble::NoCard) => return Err(Trouble::NoCard),
                Err(_) => from = at + 1,
            }
        }
    }
}

/// None is that no mod can say that it knows them.
const fn family(protocol: Protocol) -> Option<Family> {
    Some(match protocol {
        Protocol::Iso14443_3a | Protocol::Iso14443_4a => Family::TypeA,
        Protocol::Iso14443_3b | Protocol::Iso14443_4b => Family::TypeB,
        Protocol::Iso15693_3 => Family::Iso15693,
        Protocol::Felica => Family::Felica,
        Protocol::Ultralight => Family::Ultralight,
        Protocol::Desfire => Family::Desfire,
        Protocol::Slix => Family::Slix,
        Protocol::St25tb => Family::St25tb,
        Protocol::Ntag4xx => Family::Ntag4xx,
        Protocol::Type4 => Family::Type4,
        Protocol::Emv => Family::Emv,
        Protocol::Classic | Protocol::Plus => return None,
    })
}
