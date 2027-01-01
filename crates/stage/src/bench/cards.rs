// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, ContactKeys, Lasts, Missing, Nature, OnCoil, Part, Refusal, Rfid, Right, WAVES, WireTalk,
    ibutton::{Changes, Speed},
    rfid::{Gaps, Waves},
    signal::Carrier,
};

use super::{Act, Does, Hears, Tools, Used};

/// For how long they go out once, in milliseconds.
fn length(waves: &[Waves]) -> u32 {
    let micros: u64 = waves.iter().map(|wave| (u64::from(wave.on) + u64::from(wave.off)) * u64::from(wave.times)).sum();
    u32::try_from(micros.div_ceil(1000)).unwrap_or(u32::MAX).max(1)
}

fn all(waves: &mut dyn Iterator<Item = Waves>) -> Result<Vec<Waves>, Refusal> {
    let waves: Vec<_> = waves.take(WAVES + 1).collect();
    if waves.len() > WAVES { Err(Refusal::NotPossible) } else { Ok(waves) }
}

impl Rfid for Tools<'_> {
    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Rfid, Right::Card, Hears::Field)
    }

    fn listen(&mut self, field: Carrier) -> Result<(), Refusal> {
        is_field(field)?;
        self.listen(Part::Rfid, Right::Card, Hears::Raw)
    }

    fn send(&mut self, how: OnCoil, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        let waves = all(waves)?;
        self.check(Part::Rfid, Right::Card, Nature::Sends)?;
        let (does, lasts) = match how {
            OnCoil::Ask(field) => {
                is_field(field)?;
                (Does::Asks, Lasts::UntilStopped)
            }
            OnCoil::Load(lasts) | OnCoil::Bare(lasts) => (Does::Works, lasts),
        };
        let mut gaps = Gaps::NEW;
        waves.iter().for_each(|wave| gaps.feed(*wave));
        let is_final = does == Does::Asks && gaps.are_final();
        if is_final && !self.has_final_key(Part::Rfid) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.begin(Part::Rfid, does, length(&waves), lasts, Act::OnCoil(how, waves));
        if is_final {
            self.bench.used = Some(Used { part: Part::Rfid, is_final });
        }
        Ok(())
    }
}

/// Whether the device can make a field like this.
fn is_field(Carrier { frequency, duty }: Carrier) -> Result<(), Refusal> {
    let is_right = (10_000..=1_000_000).contains(&frequency) && (1..=990_000).contains(&duty);
    if is_right { Ok(()) } else { Err(Refusal::NotPossible) }
}

impl Tools<'_> {
    /// Whether the app may say to the key what it is about to say, which it heard `before`.
    fn may_talk(&mut self, before: Changes) -> Result<(), Refusal> {
        let changes = before.are_there() || self.bench.key.are_there();
        self.check(Part::ContactKey, Right::Card, if changes { Nature::Sends } else { Nature::Listens })?;
        let with = self.bench.uses.entry(Part::ContactKey).or_default();
        if with.listens != Some(Hears::Raw) || with.begun.is_some() {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        if changes && !with.keeps {
            self.bench.used = Some(Used { part: Part::ContactKey, is_final: false });
        }
        Ok(())
    }
}

impl ContactKeys for Tools<'_> {
    fn listen(&mut self) -> Result<(), Refusal> {
        self.listen(Part::ContactKey, Right::Card, Hears::Raw)
    }

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if how.pause > WireTalk::LONGEST_PAUSE {
            return Err(Refusal::NotPossible);
        }
        if how.has_reset {
            self.bench.key = Changes::NEW;
        }
        let before = self.bench.key;
        write.iter().for_each(|byte| self.bench.key.byte(*byte));
        read.iter().for_each(|_| self.bench.key.byte(0xFF));
        self.may_talk(before)?;
        let answer = self.bench.ask(Part::ContactKey, write, self.now);
        if how.has_reset && answer.is_none() {
            return Err(Refusal::Missing(Missing::Chip));
        }
        // What nobody says is high.
        let said = answer.unwrap_or_default().into_iter().chain(std::iter::repeat(0xFF));
        read.iter_mut().zip(said).for_each(|(place, byte)| *place = byte);
        Ok(())
    }

    fn bit(&mut self, bit: bool, _: Speed) -> Result<bool, Refusal> {
        let before = self.bench.key;
        self.bench.key.bit(bit);
        self.may_talk(before)?;
        let answer = self.bench.ask(Part::ContactKey, &[bit.into()], self.now);
        Ok(bit && answer.is_none_or(|answer| answer.first().is_none_or(|seen| seen & 1 == 1)))
    }

    fn say(&mut self, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal> {
        let act = Act::SaysAsKey(all(waves)?);
        self.work(Part::ContactKey, Right::Card, Does::Works, act)
    }

    fn be(&mut self, number: [u8; 8], memory: &[u8]) -> Result<(), Refusal> {
        self.work(Part::ContactKey, Right::Card, Does::Works, Act::IsKey(number, memory.to_vec()))?;
        self.bench.in_key = memory.to_vec();
        Ok(())
    }

    fn memory(&mut self, at: u16, into: &mut [u8]) -> Result<usize, Refusal> {
        self.check(Part::ContactKey, Right::Card, Nature::Listens)?;
        let left = self.bench.in_key.get(usize::from(at)..).unwrap_or_default();
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        Ok(count)
    }
}
