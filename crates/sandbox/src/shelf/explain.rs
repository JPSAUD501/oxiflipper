// SPDX-License-Identifier: GPL-3.0-only

//! What the mods say about a card that was read.

use oxiflipper_calls::{LONGEST_FACTS, Reader, Writer};
use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_kit::Family;
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    Files,
    mods::{Key, Trouble},
};

use super::{
    Keeper, Machine, Opening, Prepared,
    counter::{Counter, Item},
    index,
};
use crate::apart::apart;

/// What one mod says.
pub struct Facts {
    bytes: [u8; LONGEST_FACTS],
    length: usize,
}

impl Facts {
    const NONE: Self = Self { bytes: [0; _], length: 0 };

    /// One that has no room is left out. A mod cannot say more than there is room for.
    pub fn add(&mut self, fact: Fact<'_>) {
        let mut to = Writer::new(&mut self.bytes[self.length..]);
        to.put(fact);
        self.length += to.finish().unwrap_or_default();
    }
}

impl<M: Machine> Keeper<'_, M> {
    /// Asks those that the person allowed, in the order of the list, until one says something.
    pub(super) async fn explain(&mut self, counter: &Counter, protocol: Protocol, file: &Line) -> Result<(), Trouble> {
        let Some(family) = family(protocol) else { return Ok(()) };
        for at in 0..self.count().await? {
            let record = {
                let files = &mut Files::new(self.card);
                let mut list = index::open(files).await?;
                index::read(files, &mut list, at).await?
            };
            let Some(key) = record.key().filter(|_| record.explains.has(family)) else { continue };
            let facts = match apart(|| self.ask_one(&key, record.id.as_str(), file)).await {
                Ok(facts) => facts,
                Err(Trouble::NoCard) => return Err(Trouble::NoCard),
                // Another one may know it.
                Err(_) => continue,
            };
            let mut from = Reader::new(&facts.bytes[..facts.length]);
            while let Ok(fact) = from.take::<Fact<'_>>() {
                counter.offer(Item::Fact { name: Text::of(fact.name), value: Line::of(fact.value) }).await;
            }
            if facts.length > 0 {
                return Ok(());
            }
        }
        Ok(())
    }

    async fn ask_one(&mut self, key: &Key, id: &str, file: &Line) -> Result<Facts, Trouble> {
        let Prepared { path, folder, allowed, memory, shelf } = &self.prepare(key).await?;
        let mut facts = Facts::NONE;
        let opening = Opening {
            card: self.card,
            id,
            path: path.as_str(),
            folder,
            allowed: *allowed,
            memory: *memory,
            file: Some(file.as_str()),
            shelf: shelf.as_ref(),
        };
        self.machine.explain(opening, &mut facts).await?;
        Ok(facts)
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
