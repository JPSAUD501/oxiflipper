// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, ContactKeys, KeyRole, Lasts, Nature, PULSES, Part, Refusal, Rfid, Right,
    rfid::{Card, Demodulation, em4305, t5577},
    signal::{Carrier, Pulse},
};

use super::{A_WHILE, Act, Does, Hears, Tools, Used, length};

impl Rfid for Tools<'_> {
    fn read(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Rfid, Right::Card, Hears::Cards)
    }

    fn be(&mut self, card: &Card) -> Result<(), Refusal> {
        self.work(Part::Rfid, Right::Card, Does::Works, Act::IsTag(*card))
    }

    fn write(&mut self, card: &Card) -> Result<(), Refusal> {
        self.work(Part::Rfid, Right::Card, Does::Works, Act::WritesTag(*card))
    }

    fn write_t5577(&mut self, image: &t5577::Image, _: t5577::Password, _: t5577::Password) -> Result<(), Refusal> {
        self.work(Part::Rfid, Right::Card, Does::Works, Act::WritesBlocks(image.blocks().to_vec()))
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Rfid, Right::Card, Hears::Field)
    }

    fn hold_field(&mut self, frequency: u32) -> Result<(), Refusal> {
        if !(100_000..=150_000).contains(&frequency) {
            return Err(Refusal::NotPossible);
        }
        self.work(Part::Rfid, Right::Card, Does::Works, Act::HoldsField(Part::Rfid))
    }

    fn send_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        let act = Act::TurnsCoil(pulses.to_vec(), lasts);
        self.begin(Part::Rfid, Does::Works, length(pulses.iter().copied()), lasts, act);
        Ok(())
    }

    fn read_only(&mut self, how: Demodulation) -> Result<(), Refusal> {
        self.listen(Part::Rfid, Right::Card, Hears::CardsBy(how))
    }

    fn record(&mut self, file: &str, field: Carrier) -> Result<(), Refusal> {
        is_field(field)?;
        self.listen(Part::Rfid, Right::Card, Hears::Records)?;
        self.bench.log(self.now, Act::Saves(Part::Rfid, file.to_owned()));
        Ok(())
    }

    fn play(&mut self, file: &str, lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        self.begin(Part::Rfid, Does::Works, A_WHILE, lasts, Act::File(Part::Rfid, file.to_owned()));
        Ok(())
    }

    fn listen(&mut self, field: Carrier) -> Result<(), Refusal> {
        is_field(field)?;
        self.listen(Part::Rfid, Right::Card, Hears::Raw)
    }

    fn ask(&mut self, field: Carrier, pulses: &[Pulse]) -> Result<(), Refusal> {
        is_field(field)?;
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        let act = Act::Raw(Part::Rfid, field, pulses.to_vec(), Lasts::Once);
        self.work(Part::Rfid, Right::Card, Does::Asks, act)
    }

    fn be_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal> {
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        if pulses.len() > PULSES {
            return Err(Refusal::NotPossible);
        }
        let act = Act::LoadsField(pulses.to_vec(), lasts);
        self.begin(Part::Rfid, Does::Works, length(pulses.iter().copied()), lasts, act);
        Ok(())
    }

    fn write_em4305(&mut self, image: &em4305::Image) -> Result<(), Refusal> {
        self.work(Part::Rfid, Right::Card, Does::Works, Act::WritesWords(image.words().collect()))
    }

    fn write_blocks(&mut self, blocks: &[t5577::Block], password: t5577::Password) -> Result<(), Refusal> {
        let write = t5577::write_blocks(blocks, password).ok_or(Refusal::NotPossible)?;
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        self.begin(Part::Rfid, Does::Works, length(write), Lasts::Once, Act::WritesSome(blocks.to_vec()));
        Ok(())
    }

    fn lock_block(&mut self, block: t5577::Block, password: t5577::Password) -> Result<(), Refusal> {
        let write = t5577::write_block(block.page, block.at, block.data, true, password).ok_or(Refusal::NotPossible)?;
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        if !self.has_final_key(Part::Rfid) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.begin(Part::Rfid, Does::Works, length(write), Lasts::Once, Act::Locks(block));
        self.bench.used = Some(Used { part: Part::Rfid, is_final: true });
        Ok(())
    }
}

/// Whether the device can make a field like this.
fn is_field(Carrier { frequency, duty }: Carrier) -> Result<(), Refusal> {
    let is_right = (10_000..=1_000_000).contains(&frequency) && (1..=1_000_000).contains(&duty);
    if is_right { Ok(()) } else { Err(Refusal::NotPossible) }
}

impl ContactKeys for Tools<'_> {
    fn read(&mut self) -> Result<(), Refusal> {
        self.listen(Part::ContactKey, Right::Card, Hears::Cards)
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.check(Part::ContactKey, Right::Card, Nature::Listens)?;
        self.bench.log(self.now, Act::Saves(Part::ContactKey, file.to_owned()));
        Ok(())
    }

    fn be(&mut self, key: KeyRole<'_>) -> Result<(), Refusal> {
        let act = match key {
            KeyRole::Key(key) => Act::IsKey(key),
            KeyRole::File(file) => Act::File(Part::ContactKey, file.to_owned()),
        };
        self.work(Part::ContactKey, Right::Card, Does::Works, act)
    }

    fn write(&mut self, key: KeyRole<'_>) -> Result<(), Refusal> {
        let act = match key {
            KeyRole::Key(key) => Act::WritesKey(key),
            KeyRole::File(file) => Act::File(Part::ContactKey, file.to_owned()),
        };
        self.work(Part::ContactKey, Right::Card, Does::Works, act)
    }
}
