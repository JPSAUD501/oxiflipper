// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Hardware, News, OnCoil, Part, Refusal,
    rfid::{Card, Demodulation, Progress, Reader, Writing, waves},
    signal::{Carrier, Pulse},
};

use crate::{Seen, There, Try, is_over};

/// Reads cards of 125 kHz, and makes blanks into them.
pub struct Tags {
    there: There<Card>,
    reader: Reader,
    does: Does,
}

enum Does {
    Nothing,
    Reads(Reads),
    Writes(Writes),
}

/// The two ways to hear a card take turns, and one that hears one keeps its turn for as long as that is there.
struct Reads {
    only: Option<Demodulation>,
    way: Demodulation,
    /// What comes before this says nothing, because the field is new.
    settled: u32,
    end: u32,
    has_begun: bool,
}

/// Nobody knows which chip a blank has, so each try is for the other one.
struct Writes {
    card: Card,
    writing: Writing,
    is_t5577: bool,
    start: u32,
    stage: Stage,
    until: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Rests,
    /// The gaps go out.
    Says,
    /// The field of the other way settles.
    Settles,
    Hears,
}

/// Every blank is written in this field, whatever card it becomes.
const FIELD: Carrier = Demodulation::Ask.field();

/// For the longest pulse that a driver still has after the time is over, in milliseconds.
const MORE: u32 = 20;

impl Tags {
    pub const fn new() -> Self {
        Self { there: There(None), reader: Reader::new(Demodulation::Ask), does: Does::Nothing }
    }

    /// Each card that comes near is a [`Seen::There`], from both ways to hear them or only from this one. It begins as
    /// [`Rfid::listen`](oxiflipper_kit::Rfid::listen) does.
    pub fn read(&mut self, hardware: &mut dyn Hardware, only: Option<Demodulation>, now: u32) -> Result<(), Refusal> {
        self.there = There(None);
        self.hear(hardware, only, only.unwrap_or(Demodulation::Ask), now)
    }

    /// Makes the blank that is there this card, again and again until one took it. The key that the person pressed is for
    /// all of it, as with [`Hardware::keep_sending`]. What is not for a blank is [`Refusal::NotPossible`].
    pub fn write(&mut self, hardware: &mut dyn Hardware, card: &Card, now: u32) -> Result<(), Refusal> {
        let has_chip = card.t5577().is_some() || card.em4305().is_some();
        let writing = Writing::new(card).filter(|_| has_chip).ok_or(Refusal::NotPossible)?;
        hardware.keep_sending(Part::Rfid)?;
        let is_t5577 = card.t5577().is_some();
        let mut writes = Writes { card: *card, writing, is_t5577, start: now, stage: Stage::Rests, until: now };
        writes.say(hardware, now)?;
        self.does = Does::Writes(writes);
        Ok(())
    }

    /// When [`wake`](Self::wake) is next.
    pub fn wakes(&self) -> Option<u32> {
        match &self.does {
            Does::Nothing => None,
            Does::Reads(reads) => Some(reads.end),
            Does::Writes(writes) => Some(writes.until),
        }
    }

    pub fn wake(&mut self, hardware: &mut dyn Hardware, now: u32) -> Result<Option<Seen<Card>>, Refusal> {
        match &mut self.does {
            Does::Reads(Reads { only, way, end, .. }) if is_over(*end, now) => {
                let (only, way) = (*only, *way);
                let gone = self.there.misses(Reader::PATIENCE, now);
                self.end_at(now.wrapping_add(Reader::PATIENCE));
                let other = if way == Demodulation::Ask { Demodulation::Psk } else { Demodulation::Ask };
                match only.map_or_else(|| self.hear(hardware, None, other, now), |_| Ok(())) {
                    // Under the lock it stays with this way, and goes on after it.
                    Ok(()) | Err(Refusal::NotAllowed(Ban::Locked)) => Ok(gone),
                    Err(refusal) => Err(refusal),
                }
            }
            Does::Writes(writes) if is_over(writes.until, now) => {
                let way = writes.card.protocol().demodulation();
                match writes.stage {
                    Stage::Rests => writes.say(hardware, now)?,
                    Stage::Says if way == Demodulation::Psk => {
                        hardware.rfid().send(OnCoil::Ask(way.field()), &mut core::iter::empty())?;
                        (writes.stage, writes.until) = (Stage::Settles, now.wrapping_add(Reader::SETTLE));
                    }
                    Stage::Says | Stage::Settles => {
                        self.reader = Reader::new(way);
                        (writes.stage, writes.until) = (Stage::Hears, now.wrapping_add(Writing::READ_BACK));
                    }
                    Stage::Hears => return Ok(Some(self.judge(hardware, None, now))),
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// Takes what the app hears, all of it.
    pub fn news(&mut self, hardware: &mut dyn Hardware, news: &News<'_>, now: u32) -> Option<Seen<Card>> {
        match news {
            News::Pulses(Part::Rfid, pulses) => self.pulses(hardware, pulses, now),
            News::Silence(Part::Rfid) | News::Broken(Part::Rfid, _) => {
                self.reader = Reader::new(self.way()?);
                None
            }
            News::Lost(Part::Rfid, _) | News::Ended(Part::Rfid, _) => {
                self.does = Does::Nothing;
                None
            }
            _ => None,
        }
    }

    fn way(&self) -> Option<Demodulation> {
        match &self.does {
            Does::Nothing => None,
            Does::Reads(reads) => Some(reads.way),
            Does::Writes(writes) => Some(writes.card.protocol().demodulation()),
        }
    }

    fn pulses(&mut self, hardware: &mut dyn Hardware, pulses: &[Pulse], now: u32) -> Option<Seen<Card>> {
        match &mut self.does {
            Does::Nothing => None,
            Does::Reads(reads) => {
                let card = pulses.iter().filter_map(|pulse| self.reader.feed(*pulse)).last();
                if let Some(card) = card.filter(|_| is_over(reads.settled, now)) {
                    reads.end = now.wrapping_add(Reader::PATIENCE);
                    return self.there.sees(card, now);
                }
                // The first sign of a card gives it the time to be heard whole, but only once: noise can look like one.
                if self.reader.hint().is_some() && !reads.has_begun {
                    reads.has_begun = true;
                    reads.end = now.wrapping_add(Reader::PATIENCE);
                }
                self.there.misses(Reader::PATIENCE, now)
            }
            Does::Writes(writes) if writes.stage == Stage::Hears => {
                let card = pulses.iter().find_map(|pulse| self.reader.feed(*pulse))?;
                Some(self.judge(hardware, Some(card), now))
            }
            Does::Writes(_) => None,
        }
    }

    fn hear(
        &mut self,
        hardware: &mut dyn Hardware,
        only: Option<Demodulation>,
        way: Demodulation,
        now: u32,
    ) -> Result<(), Refusal> {
        hardware.rfid().listen(way.field())?;
        self.reader = Reader::new(way);
        let settled = now.wrapping_add(Reader::SETTLE);
        let end = settled.wrapping_add(Reader::PATIENCE);
        self.does = Does::Reads(Reads { only, way, settled, end, has_begun: false });
        Ok(())
    }

    fn end_at(&mut self, time: u32) {
        if let Does::Reads(reads) = &mut self.does {
            reads.end = time;
        }
    }

    fn judge(&mut self, hardware: &mut dyn Hardware, heard: Option<Card>, now: u32) -> Seen<Card> {
        let Does::Writes(writes) = &mut self.does else { return Seen::Tried(Try::Nothing) };
        let how = match writes.writing.judge(heard, now.wrapping_sub(writes.start)) {
            Progress::Written => {
                hardware.stop(Part::Rfid);
                self.does = Does::Nothing;
                return Seen::Written;
            }
            Progress::Again if heard.is_some() => Try::Other,
            Progress::Again => Try::Nothing,
            Progress::Refused => Try::Refused,
            Progress::Slow => Try::Slow,
        };
        writes.is_t5577 = !writes.is_t5577;
        (writes.stage, writes.until) = (Stage::Rests, now.wrapping_add(Writing::PAUSE));
        Seen::Tried(how)
    }
}

impl Default for Tags {
    fn default() -> Self {
        Self::new()
    }
}

impl Writes {
    fn say(&mut self, hardware: &mut dyn Hardware, now: u32) -> Result<(), Refusal> {
        let for_t5577 = self.card.t5577().and_then(|image| image.write(None, None));
        let for_em4305 = self.card.em4305().map(|image| image.write(None));
        let took = match (for_t5577, for_em4305) {
            (Some(gaps), other) if self.is_t5577 || other.is_none() => say(hardware, gaps),
            (_, Some(gaps)) => say(hardware, gaps),
            _ => Err(Refusal::NotPossible),
        }?;
        (self.stage, self.until) = (Stage::Says, now.wrapping_add(took));
        Ok(())
    }
}

/// Says this to a blank, and gives how long that takes in milliseconds.
fn say(hardware: &mut dyn Hardware, gaps: impl Iterator<Item = Pulse> + Clone) -> Result<u32, Refusal> {
    hardware.rfid().send(OnCoil::Ask(FIELD), &mut waves(gaps.clone()))?;
    let length: u32 = gaps.map(|pulse| pulse.length()).sum();
    Ok(Writing::HALT + Writing::WAKE + length / 1000 + MORE)
}
