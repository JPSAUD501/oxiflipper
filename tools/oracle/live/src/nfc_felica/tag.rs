// SPDX-License-Identifier: GPL-3.0-only

//! A tag of ISO15693.

use oxiflipper_iso15693::Card;

use super::{Answer, Curious, Question, Tag, Why, array, frame_v};
use crate::chance::Chance;

pub fn some(chance: &mut Chance) -> Tag {
    let mut uid: [u8; 8] = array(chance);
    uid[0] = 0xE0;
    // One of NXP would be a SLIX.
    if uid[1] == 0x04 {
        uid[1] = 0x07;
    }
    with_uid(chance, uid)
}

pub fn with_uid(chance: &mut Chance, uid: [u8; 8]) -> Tag {
    let mut tag = Tag::new();
    tag.uid = uid;
    (tag.dsfid, tag.afi, tag.ic) = (Some(chance.byte()), Some(chance.byte()), Some(chance.byte()));
    tag.format(1 + chance.below(28) as u16, if chance.one_in(4) { 1 + chance.below(8) as u8 } else { 4 });
    for at in 0..tag.blocks() {
        let block = chance.bytes(tag.size().into());
        assert!(tag.write(at, &block));
        if chance.one_in(5) {
            tag.lock(at);
        }
    }
    (tag.is_afi_locked, tag.is_dsfid_locked) = (chance.one_in(4), chance.one_in(4));
    tag
}

pub struct Asker {
    uid: [u8; 8],
    afi: u8,
    blocks: usize,
    size: usize,
    /// Ours is, or Momentum's, which also is when everybody was told to be.
    is_quiet: bool,
    /// Some blocks were written with one command, and in Momentum's that went somewhere else.
    wrote_many: bool,
    /// The last write waits for the end that the reader sends.
    waits: bool,
}

const INVENTORY: u8 = 0x01;
const STAY_QUIET: u8 = 0x02;
const READ: u8 = 0x20;
pub const READ_MANY: u8 = 0x23;
const WRITE_MANY: u8 = 0x24;
const SELECT: u8 = 0x25;
const RESET: u8 = 0x26;
const WRITE_AFI: u8 = 0x27;
const WRITE_DSFID: u8 = 0x29;
const OPTION: u8 = 0x40;

pub const APPLICATION: &str = "Momentum answers a search for another application with no number, and does not know that \
                               one can stand for its whole family";
pub const MASK: &str = "Momentum takes the length of what is searched for as bytes";
pub const SLOTS: &str = "Momentum answers in the first slot, whatever the number of the tag";
pub const ONE_TOO_MANY: &str = "Momentum reads one block more than the question asks for";
pub const ELSEWHERE: &str = "Momentum writes some blocks somewhere else";
pub const STOPPED: &str = "Momentum stops when some blocks are written that end behind the last one";
pub const FORGOTTEN: &str = "Momentum forgets its answer while it waits for the end that the reader sends";
const STILL_WAITS: &str = "Momentum still waits for the end of an earlier write when the reader asks something else";
pub const QUIET: &str = "a quiet tag of Momentum answers questions to everybody, and none to itself, and can be told \
                         to be quiet together with all others";
pub const TWO_BYTES: &str = "Momentum wants two bytes for an AFI and a DSFID";
pub const ERRORS: &str = "Momentum has one error for everything, and is silent about what it does not know";

impl Asker {
    pub fn new(card: &Card) -> Self {
        Self {
            uid: card.uid,
            afi: card.afi.unwrap_or_default(),
            blocks: card.blocks().into(),
            size: card.size().into(),
            is_quiet: false,
            wrote_many: false,
            waits: false,
        }
    }

    fn search(&self, chance: &mut Chance) -> Question {
        let slots = if chance.one_in(3) { 0 } else { 0x20 };
        let mut bytes = vec![0x06 | slots, INVENTORY];
        if chance.one_in(3) {
            bytes[0] |= 0x10;
            bytes.push(chance.pick(&[0, self.afi, self.afi & 0xF0, self.afi ^ 0x01, self.afi ^ 0x10]));
        }
        let known = if chance.one_in(3) { chance.below(61) } else { 0 };
        let mut uid = self.uid;
        uid.reverse();
        if chance.one_in(3) {
            uid[0] ^= 1;
        }
        bytes.push(known as u8);
        bytes.extend(&uid[..known.div_ceil(8)]);
        Question::both("a search", frame_v(&bytes))
    }

    /// A question to this tag, to all, or to another one.
    pub fn about(&self, chance: &mut Chance, name: &'static str, command: &[u8], parameters: &[u8]) -> Question {
        let mut bytes = vec![0x02];
        bytes.extend(command);
        if chance.one_in(2) {
            bytes[0] |= 0x20;
            let mut uid = self.uid;
            uid.reverse();
            if chance.one_in(12) {
                uid[3] ^= 1;
            }
            bytes.extend(uid);
        }
        bytes.extend(parameters);
        Question::both(name, frame_v(&bytes))
    }

    fn block(&self, chance: &mut Chance) -> usize {
        if chance.one_in(10) { self.blocks + chance.below(3) } else { chance.below(self.blocks) }
    }
}

impl Curious for Asker {
    fn next(&mut self, chance: &mut Chance) -> Option<Question> {
        if self.waits {
            return Some(Question::both("the end of a write that waits", frame_v(&[])));
        }
        let at = self.block(chance) as u8;
        let some = chance.below(4);
        let mut data = chance.bytes(self.size);
        if chance.one_in(20) {
            data.push(0);
        }
        Some(match chance.below(17) {
            0 => return None,
            1 | 2 => self.search(chance),
            3 => self.about(chance, "what it is", &[0x2B], &[]),
            4 | 5 => with_option(self.about(chance, "one block", &[READ], &[at]), chance),
            6 => with_option(self.about(chance, "some blocks", &[READ_MANY], &[at, some as u8]), chance),
            7 | 8 => with_option(self.about(chance, "a write", &[0x21], &[&[at][..], &data].concat()), chance),
            9 => {
                let data = chance.bytes(self.size * (some + 1));
                let parameters = [&[at, some as u8][..], &data].concat();
                self.about(chance, "a write to some blocks", &[WRITE_MANY], &parameters)
            }
            10 => self.about(chance, "a lock", &[0x22], &[at]),
            11 => self.about(chance, "the locks", &[0x2C], &[at, some as u8]),
            12 => self.about(chance, "be quiet", &[STAY_QUIET], &[]),
            13 => {
                let command = chance.pick(&[SELECT, RESET]);
                self.about(chance, "a selection", &[command], &[])
            }
            14 => {
                let command = chance.pick(&[WRITE_AFI, WRITE_DSFID]);
                let new = chance.byte();
                self.about(chance, "an AFI or DSFID", &[command], &[new])
            }
            15 => {
                let command = chance.pick(&[0x28, 0x2A]);
                self.about(chance, "a lock of an AFI or DSFID", &[command], &[])
            }
            _ => {
                let command = chance.pick(&[0x2D, 0x30, 0x3B, 0x7F]);
                self.about(chance, "an unknown command", &[command], &[])
            }
        })
    }

    fn why(&self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) -> Option<Why> {
        let bytes = question.ours.bytes();
        if self.is_quiet {
            return Why::over(QUIET);
        }
        if bytes.is_empty() {
            return (theirs == Some(&[])).then_some(()).and_then(|()| Why::over(FORGOTTEN));
        }
        if self.waits && theirs.is_none() {
            return Why::over(STILL_WAITS);
        }
        let (flags, command) = (bytes[0], bytes[1]);
        if flags & 0x04 != 0 {
            let has_afi = flags & 0x10 != 0;
            let known = bytes[if has_afi { 3 } else { 2 }];
            return if has_afi && bytes[2] != 0 && theirs == Some(&[0]) {
                Why::over(APPLICATION)
            } else if known != 0 && (ours.is_none() || theirs.is_none()) {
                Why::goes_on(MASK)
            } else if flags & 0x20 == 0 && ours.is_none() {
                Why::over(SLOTS)
            } else {
                None
            };
        }
        // What is refused is refused by both.
        if ours.is_some_and(|ours| ours[0] == 1) && theirs.is_none_or(|theirs| theirs == [0x01, 0x0F]) {
            return Why::goes_on(ERRORS);
        }
        match command {
            WRITE_AFI | WRITE_DSFID if ours == Some(&[0]) && theirs.is_none() => Why::over(TWO_BYTES),
            READ_MANY if ours?[0] == 0 && self.wrote_many => Why::over(ELSEWHERE),
            READ_MANY if ours?[0] == 0 => {
                let step = self.size + usize::from(flags & OPTION != 0);
                let (ours, theirs) = (ours?, theirs?);
                let is_known = theirs.starts_with(ours) && theirs.len() == ours.len() + step
                    || theirs == [0x01, 0x0F] && after(bytes) >= self.blocks;
                is_known.then_some(()).and_then(|()| Why::goes_on(ONE_TOO_MANY))
            }
            // It has an empty answer where there is no block.
            READ_MANY if ours?[0] == 1 && theirs? == [0] => Why::goes_on(ONE_TOO_MANY),
            READ if self.wrote_many => Why::over(ELSEWHERE),
            WRITE_MANY if ours?[0] == 1 || theirs?[0] == 1 => Why::over(ELSEWHERE),
            _ => None,
        }
    }

    fn why_stopped(&self, question: &Question) -> Option<&'static str> {
        (question.ours.bytes().get(1) == Some(&WRITE_MANY)).then_some(STOPPED)
    }

    fn told(&mut self, question: &Question, ours: Answer<'_>, _: Answer<'_>) {
        let bytes = question.ours.bytes();
        let Some(&[flags, command]) = bytes.first_chunk() else {
            self.waits = false;
            return;
        };
        let mut uid = self.uid;
        uid.reverse();
        let is_for_it = flags & 0x20 != 0 && bytes.get(2..10) == Some(&uid);
        match command {
            STAY_QUIET if is_for_it || flags & 0x20 == 0 => self.is_quiet = true,
            WRITE_MANY if ours == Some(&[0]) => self.wrote_many = true,
            0x21 | 0x22 if flags & 0x44 == OPTION && ours.is_none() => {
                self.waits |= flags & 0x20 == 0 || is_for_it;
            }
            _ => {}
        }
    }
}

/// The block behind the ones that a question is about.
pub fn after(bytes: &[u8]) -> usize {
    let [.., at, more, _, _] = bytes else { return 0 };
    usize::from(*at) + usize::from(*more) + 1
}

pub fn with_option(question: Question, chance: &mut Chance) -> Question {
    if !chance.one_in(4) {
        return question;
    }
    let mut bytes = question.ours.bytes().to_vec();
    bytes.truncate(bytes.len() - 2);
    bytes[0] |= OPTION;
    Question::both(question.name, frame_v(&bytes))
}
