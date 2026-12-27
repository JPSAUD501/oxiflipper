// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    ContactKeys, KeyRole, Lasts, Nature, PULSES, Part, Refusal, Rfid, Right,
    rfid::{Card, t5577},
    signal::Pulse,
};

use super::{Act, Does, Hears, Tools, length};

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
