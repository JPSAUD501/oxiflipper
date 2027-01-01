// SPDX-License-Identifier: GPL-3.0-only

//! What is read of a mod before it opens.

use core::alloc::Layout;

use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::{Line, Text};
use oxiflipper_kit::Family;
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    Files,
    mods::{Key, Refusal, Trouble},
};
use oxiflipper_stays::Stays;

use super::{
    Errand,
    file::{self, Reader, trouble},
    grants::HomeName,
    index::{self, path_of},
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

impl Errand<'_> {
    pub(super) async fn ready(&self, count: u16, key: &Key) -> Result<Ready, Trouble> {
        let Key::Mod(id) = key else { return Err(Trouble::Refused(Refusal::Missing)) };
        let whole = path_of(self.card, count, key).await?;
        let mut file = Reader::open(self.card, path(whole.as_str()).map_err(trouble)?).await.map_err(trouble)?;
        let mut room = [0; LONGEST_CARD];
        let package = Package::look(&mut file, &mut room).await.map_err(file::refused)?;
        // The file could be another one since the list was made.
        if package.card.id != id.as_str() {
            return Err(Trouble::NotFound);
        }
        let mut files = Files::new(self.card);
        let known = self.grants.find(&mut files, &package).await.map_err(trouble)?;
        let allowed = known.allowed().ok_or(Trouble::Unsigned)?;
        let folder = known.folder.ok_or(Trouble::Refused(Refusal::Damaged))?;
        old::take_over(&mut files, &package.card, &folder).await.map_err(trouble)?;
        let (memory, shelf) = (package.memory(), package.shelf());
        Ok(Ready { at: 0, id: id.clone(), path: whole, folder, allowed, memory, shelf })
    }

    /// The next one that could say something about such a card, in the order of the list. One that cannot open is left out,
    /// because another one may know it.
    pub(super) async fn who_knows(&self, count: u16, protocol: Protocol) -> Result<Option<Ready>, Trouble> {
        let Some(family) = family(protocol) else { return Ok(None) };
        for at in self.from..count {
            let record = {
                let files = &mut Files::new(self.card);
                let mut list = index::open(files).await?;
                index::read(files, &mut list, at).await?
            };
            let Some(key) = record.key().filter(|_| record.explains.has(family)) else { continue };
            match self.ready(count, &key).await {
                Ok(ready) => return Ok(Some(Ready { at, ..ready })),
                Err(Trouble::NoCard) => return Err(Trouble::NoCard),
                Err(_) => {}
            }
        }
        Ok(None)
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
