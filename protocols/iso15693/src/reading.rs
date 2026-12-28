// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Dialog, Frame, Question, Told};

use crate::command::{
    ADDRESSED, FAST, HAS_APPLICATION, HAS_DSFID, HAS_IC, HAS_LONG_NUMBERS, HAS_MEMORY, INFO, LONG, READ, SECURITY,
    ask_block, extend_uid,
};
use crate::losses::{Losses, Next};
use crate::{ANSWER, Card, Named, answered, ask};

/// How many blocks a tag can have when their numbers have one byte.
const MOST_BLOCKS: u16 = 256;
/// How many blocks to ask the security of at once.
const SECURITIES: u16 = 32;

/// Reads all that a tag gives, into a card.
///
/// Not every tag says how much memory it has. Then all blocks are asked for until there is no more. A block that the tag
/// does not give is missing, and the reading goes on: [`Card::missing`] says which ones those are, also when the tag left
/// halfway.
#[derive(Debug)]
pub struct Reading<'a> {
    card: &'a mut Card,
    stage: Stage,
    losses: Losses,
    /// The tag answered the first question about itself, or does not know it.
    is_info_heard: bool,
    knows_locks: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Start,
    Info,
    /// The question for tags with more than 256 blocks, which leave that out of the answer to the first one.
    LongInfo,
    Block(u16),
    /// Nobody knows how many there are.
    Probe(u16),
    Security(u16),
    Over,
}

impl<'a> Reading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self { card, stage: Stage::Start, losses: Losses::default(), is_info_heard: false, knows_locks: false }
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    /// For whoever stands on this and learns more about the tag.
    pub fn card_mut(&mut self) -> &mut Card {
        self.card
    }

    /// Whether the tag said which blocks are locked. Until then all of them look as if they were not.
    pub fn knows_locks(&self) -> bool {
        self.knows_locks
    }

    pub fn into_card(self) -> &'a mut Card {
        self.card
    }

    /// Goes on with this block, or with what comes after the last one.
    fn block(&mut self, at: u16) -> Stage {
        if at < self.card.kept() { Stage::Block(at) } else { self.security(0) }
    }

    fn security(&mut self, at: u16) -> Stage {
        if at < self.card.kept() {
            return Stage::Security(at);
        }
        self.card.has_lost_locks = false;
        Stage::Over
    }

    /// Takes what the tag says about itself. It says whether that made sense.
    fn describe(&mut self, info: &[u8], is_long: bool) -> bool {
        let Some((&[has, ref uid @ ..], mut rest)) = info.split_first_chunk::<9>() else { return false };
        let mut take = |is_there: bool, count: usize| {
            let (now, later) = rest.split_at_checked(if is_there { count } else { 0 })?;
            rest = later;
            Some(now)
        };
        let (Some(dsfid), Some(afi), Some(memory), Some(ic)) = (
            take(has & HAS_DSFID != 0, 1),
            take(has & HAS_APPLICATION != 0, 1),
            take(has & HAS_MEMORY != 0, if is_long { 3 } else { 2 }),
            take(has & HAS_IC != 0, 1),
        ) else {
            return false;
        };
        if !rest.is_empty() || u64::from_le_bytes(*uid).to_be_bytes() != self.card.uid {
            return false;
        }
        self.card.dsfid = dsfid.first().copied().or(self.card.dsfid);
        self.card.afi = afi.first().copied().or(self.card.afi);
        self.card.ic = ic.first().copied().or(self.card.ic);
        // Both are one less than what there is, because there is never none.
        let (last, size) = match *memory {
            [last, size] => (last.into(), size),
            [low, high, size] => (u16::from_le_bytes([low, high]), size),
            _ => return true,
        };
        self.card.format(last.saturating_add(1), (size & 0x1F) + 1);
        true
    }

    /// Whether this answer is good for the question, and goes on if it is.
    fn told_data(&mut self, data: &[u8]) -> bool {
        self.stage = match self.stage {
            Stage::Info | Stage::LongInfo => {
                let is_long = self.stage == Stage::LongInfo;
                if !self.describe(data, is_long) {
                    return false;
                }
                self.is_info_heard = true;
                self.card.has_lost_info = !is_long && self.card.blocks() == 0;
                match self.card.blocks() {
                    0 if is_long => Stage::Probe(0),
                    0 => Stage::LongInfo,
                    _ => self.block(0),
                }
            }
            Stage::Block(at) => {
                if !self.card.write(at, data) {
                    return false;
                }
                self.block(at + 1)
            }
            Stage::Probe(at) => {
                if at == 0 {
                    if !(1..=crate::LARGEST_BLOCK).contains(&data.len()) {
                        return false;
                    }
                    self.card.format(MOST_BLOCKS, data.len() as u8);
                }
                if !self.card.write(at, data) && at < self.card.kept() {
                    return false;
                }
                // One that there is no room for says at least that there are more.
                if at + 1 < self.card.kept() { Stage::Probe(at + 1) } else { self.security(0) }
            }
            Stage::Security(at) => {
                if data.len() != usize::from(self.securities(at)) {
                    return false;
                }
                for (block, byte) in (at..).zip(data) {
                    self.card.set_security(block, *byte);
                }
                let next = self.security(at + self.securities(at));
                self.knows_locks = next == Stage::Over;
                next
            }
            over @ (Stage::Start | Stage::Over) => over,
        };
        true
    }

    /// Goes on after a question to which the tag has no answer.
    fn refuse(&mut self) {
        self.stage = match self.stage {
            Stage::Info => {
                self.is_info_heard = true;
                Stage::LongInfo
            }
            Stage::LongInfo => {
                self.card.has_lost_info = !self.is_info_heard;
                Stage::Probe(0)
            }
            Stage::Block(at) => self.block(at + 1),
            Stage::Probe(at) => {
                self.card.end_at(at);
                self.security(0)
            }
            Stage::Security(_) => {
                self.card.has_lost_locks = false;
                Stage::Over
            }
            Stage::Start | Stage::Over => Stage::Over,
        };
    }

    /// Goes on without the answer, which got lost.
    fn lose(&mut self) {
        self.stage = match self.stage {
            Stage::Info => Stage::LongInfo,
            Stage::LongInfo => Stage::Probe(0),
            Stage::Block(at) => self.block(at + 1),
            // The block may be there, and then it is missing. Without the first one not even their size is known.
            Stage::Probe(at) if at > 0 && at + 1 < self.card.kept() => Stage::Probe(at + 1),
            Stage::Probe(at) => {
                self.card.has_lost_info |= at == 0;
                self.security(0)
            }
            Stage::Start | Stage::Security(_) | Stage::Over => Stage::Over,
        };
    }

    fn securities(&self, at: u16) -> u16 {
        (self.card.kept() - at).min(SECURITIES)
    }
}

impl<I: Named> Dialog<I> for Reading<'_> {
    fn chosen(&mut self, card: &I) {
        if self.stage == Stage::Start {
            self.card.clear();
            self.card.uid = card.uid();
            // Until it says so. It can leave before.
            self.card.has_lost_info = true;
            self.card.has_lost_locks = true;
            self.stage = Stage::Info;
        }
        self.losses.start();
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        // Every tag gives its blocks, so the silence of one says nothing.
        let is_block = matches!(self.stage, Stage::Block(_));
        match self.losses.step() {
            Next::Ask => {}
            Next::Wake => return Ask::Wake { turns_off: true },
            silent => {
                if is_block {
                    self.losses.go_on()
                } else {
                    self.losses.clear()
                }
                if silent == Next::Lost { self.lose() } else { self.refuse() }
            }
        }
        let uid = self.card.uid;
        match self.stage {
            Stage::Start | Stage::Over => return Ask::Over,
            Stage::Info => ask(question, uid, INFO, None),
            Stage::LongInfo => {
                // Here, what the reader wants to know comes before the UID.
                let all = HAS_DSFID | HAS_APPLICATION | HAS_MEMORY | HAS_IC | HAS_LONG_NUMBERS;
                question.extend(&[FAST | ADDRESSED, INFO | LONG, all]);
                extend_uid(question, uid);
            }
            Stage::Block(at) | Stage::Probe(at) => ask_block(question, uid, READ, at, false),
            Stage::Security(at) => {
                let more = self.securities(at) - 1;
                ask_block(question, uid, SECURITY, at, false);
                match at + more < MOST_BLOCKS {
                    true => question.push(more as u8),
                    false => question.extend(&more.to_le_bytes()),
                }
            }
        }
        Ask::Send(Question::new(ANSWER))
    }

    fn told(&mut self, told: Told<'_>) {
        let answer = match told {
            Told::Checked(answer) => answered(answer),
            _ => None,
        };
        match answer {
            Some(Ok(data)) if self.told_data(data) => self.losses.clear(),
            Some(Err(_)) => {
                self.losses.clear();
                self.refuse();
            }
            _ => self.losses.add(told),
        }
    }
}
