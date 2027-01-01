// SPDX-License-Identifier: GPL-3.0-only

//! The cards of 125 kHz and the keys that are held to a reader, on the side of the app.

use oxiflipper_kit::{
    ContactKeys, OnCoil, Refusal, Rfid, WAVES, WireTalk, ibutton::Speed, rfid::Waves, signal::Carrier,
};

use super::{hardware::Far, one_wire::in_rows};
use crate::{
    Bad, Reader, Request,
    cards::{KeyUse, Piece, RfidUse},
    hardware::{ROW, Rest, pieces},
};

impl Far<'_, '_> {
    fn use_rfid(&mut self, work: RfidUse<'_>) -> Result<(), Refusal> {
        self.ask(Request::Rfid(Rest::FOLLOWS), work, |_| Ok(()))
    }

    fn use_key<T>(
        &mut self,
        work: KeyUse<'_>,
        hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, Refusal> {
        self.ask(Request::ContactKey(Rest::FOLLOWS), work, hear)
    }
}

/// Gives the waves in pieces as they cross.
fn wound(
    waves: &mut dyn Iterator<Item = Waves>,
    give: &mut dyn FnMut(Piece<'_>) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let mut waves = waves.peekable();
    let (mut room, mut count) = ([0; ROW / Waves::SIZE * Waves::SIZE], 0);
    loop {
        let is_first = count == 0;
        let places = room.as_chunks_mut().0.iter_mut();
        let new = places.zip(&mut waves).map(|(place, wave)| *place = wave.to_bytes()).count();
        count += new;
        if count > WAVES {
            return Err(Refusal::NotPossible);
        }
        let is_last = waves.peek().is_none();
        give(Piece { bytes: &room[..new * Waves::SIZE], is_first, is_last })?;
        if is_last {
            return Ok(());
        }
    }
}

impl Rfid for Far<'_, '_> {
    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::WatchField)
    }

    fn listen(&mut self, field: Carrier) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Listen(field))
    }

    fn send(&mut self, how: OnCoil, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        wound(waves, &mut |piece| self.use_rfid(RfidUse::Send { how, piece }))
    }
}

impl ContactKeys for Far<'_, '_> {
    fn listen(&mut self) -> Result<(), Refusal> {
        self.use_key(KeyUse::Listen, |_| Ok(()))
    }

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        in_rows(how, write, read, &mut |how, write, into| {
            self.use_key(KeyUse::Talk { how, write, read: into.len() as u16 }, |answer| {
                into.copy_from_slice(answer.raw(into.len())?);
                Ok(())
            })
        })
    }

    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal> {
        self.use_key(KeyUse::Bit { bit, speed }, |answer| answer.take())
    }

    fn say(&mut self, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        wound(waves, &mut |piece| self.use_key(KeyUse::Say(piece), |_| Ok(())))
    }

    fn be(&mut self, number: [u8; 8], memory: &[u8]) -> Result<(), Refusal> {
        let mut is_first = true;
        pieces(memory, ROW).try_for_each(|(bytes, goes_on)| {
            let piece = Piece { bytes, is_first: core::mem::take(&mut is_first), is_last: !goes_on };
            self.use_key(KeyUse::Be { number, piece }, |_| Ok(()))
        })
    }

    fn memory(&mut self, at: u16, into: &mut [u8]) -> Result<usize, Refusal> {
        let read = into.len().min(ROW);
        self.use_key(KeyUse::Memory { at, read: read as u16 }, |answer| {
            let bytes = answer.take::<&[u8]>()?;
            into.get_mut(..bytes.len()).ok_or(Bad)?.copy_from_slice(bytes);
            Ok(bytes.len())
        })
    }
}
