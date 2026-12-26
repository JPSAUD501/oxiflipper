// SPDX-License-Identifier: GPL-3.0-only

//! The cards of 125 kHz and the keys that are held to a reader, on the side of the app.

use oxiflipper_kit::{
    ContactKeys, KeyRole, Lasts, PULSES, Refusal, Rfid,
    rfid::{Card, Demodulation, em4305, t5577},
    signal::{Carrier, Pulse},
};

use super::hardware::Far;
use crate::{
    Request,
    cards::{KeyUse, RfidUse},
    hardware::{Item, Rest, Row, pieces, row},
};

impl Far<'_, '_> {
    fn use_rfid(&mut self, work: RfidUse<'_>) -> Result<(), Refusal> {
        self.ask(Request::Rfid(Rest::FOLLOWS), work, |_| Ok(()))
    }

    fn use_key(&mut self, work: KeyUse<'_>) -> Result<(), Refusal> {
        self.ask(Request::ContactKey(Rest::FOLLOWS), work, |_| Ok(()))
    }

    fn train<'p>(
        &mut self,
        pulses: &'p [Pulse],
        work: impl Fn(Row<'p, Pulse>, bool) -> RfidUse<'p>,
    ) -> Result<(), Refusal> {
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        pieces(pulses, Pulse::MOST).try_for_each(|(piece, goes_on)| self.use_rfid(work(row(piece)?, goes_on)))
    }
}

impl Rfid for Far<'_, '_> {
    fn read(&mut self) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Read)
    }

    fn be(&mut self, card: &Card) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Be(*card))
    }

    fn write(&mut self, card: &Card) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Write(*card))
    }

    fn write_t5577(&mut self, image: &t5577::Image, old: t5577::Password, new: t5577::Password) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::WriteT5577 { image: *image, old, new })
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::WatchField)
    }

    fn hold_field(&mut self, frequency: u32) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::HoldField(frequency))
    }

    fn send_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        self.train(pulses, |pulses, goes_on| RfidUse::SendPulses { pulses, lasts, goes_on })
    }

    fn read_only(&mut self, how: Demodulation) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::ReadOnly(how))
    }

    fn record(&mut self, file: &str, field: Carrier) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Record { file, field })
    }

    fn play(&mut self, file: &str, lasts: Lasts) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Play { file, lasts })
    }

    fn listen(&mut self, field: Carrier) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::Listen(field))
    }

    fn ask(&mut self, field: Carrier, pulses: &[Pulse]) -> Result<(), Refusal> {
        self.train(pulses, |pulses, goes_on| RfidUse::Ask { field, pulses, goes_on })
    }

    fn be_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        self.train(pulses, |pulses, goes_on| RfidUse::BePulses { pulses, lasts, goes_on })
    }

    fn write_em4305(&mut self, image: &em4305::Image) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::WriteEm4305(*image))
    }

    fn write_blocks(&mut self, blocks: &[t5577::Block], password: t5577::Password) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::WriteBlocks { blocks: row(blocks)?, password })
    }

    fn lock_block(&mut self, block: t5577::Block, password: t5577::Password) -> Result<(), Refusal> {
        self.use_rfid(RfidUse::LockBlock { block, password })
    }
}

impl ContactKeys for Far<'_, '_> {
    fn read(&mut self) -> Result<(), Refusal> {
        self.use_key(KeyUse::Read)
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.use_key(KeyUse::Save(file))
    }

    fn be(&mut self, key: KeyRole<'_>) -> Result<(), Refusal> {
        self.use_key(KeyUse::Be(key))
    }

    fn write(&mut self, key: KeyRole<'_>) -> Result<(), Refusal> {
        self.use_key(KeyUse::Write(key))
    }
}
