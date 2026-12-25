// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Ban, Family, Layer, Missing, Nature, Nfc, Part, Refusal, Right, Role, Technology};

use super::{Act, Does, Hears, Tools};

impl Nfc for Tools<'_> {
    fn read(&mut self, _: &[Family]) -> Result<(), Refusal> {
        self.listen(Part::Nfc, Right::Card, Hears::Cards)
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.check(Part::Nfc, Right::Card, Nature::Listens)?;
        self.bench.log(self.now, Act::Saves(Part::Nfc, file.to_owned()));
        Ok(())
    }

    fn talk(&mut self, with: Technology) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Talks, Act::TalksTo(with))
    }

    fn exchange(&mut self, _: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal> {
        if !self.bench.does(Part::Nfc, Does::Talks) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        let answer = self.bench.ask(Part::Nfc, say, self.now).ok_or(Refusal::Missing(Missing::Card))?;
        into.get_mut(..answer.len()).ok_or(Refusal::NotPossible)?.copy_from_slice(&answer);
        Ok(answer.len())
    }

    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal> {
        let (does, act) = match card {
            Role::Ntag { memory, .. } if memory.len() > Role::LONGEST_MEMORY => return Err(Refusal::NotPossible),
            Role::Ntag { id, memory } => (Does::Works, Act::IsNtag(id, memory.to_vec())),
            Role::File(file) => (Does::Works, Act::File(Part::Nfc, file.to_owned())),
            Role::Id(card) => (Does::Works, Act::IsCard(card)),
            Role::Program { card, .. } => (Does::Answers, Act::IsCard(card)),
        };
        self.work(Part::Nfc, Right::Card, does, act)
    }

    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        if !self.bench.does(Part::Nfc, Does::Answers) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.log(self.now, Act::Answers(bytes.to_vec()));
        Ok(())
    }

    fn write(&mut self, file: &str) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Works, Act::File(Part::Nfc, file.to_owned()))
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Nfc, Right::Card, Hears::Field)
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Works, Act::HoldsField(Part::Nfc))
    }
}
