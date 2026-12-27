// SPDX-License-Identifier: GPL-3.0-only

//! ISO14443-3 type A: how a reader finds one card among several and chooses it, and the card that lets itself be chosen.

use core::slice;

use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_stays::Stays;

use crate::file::{Head, Load, Stored};
use crate::tag::reply;
use crate::{
    Bytes, Card, Checksum, Choice, Chosen, Cycles, Dialog, Frame, Heard, Hears, Listen, Protocol, Reaction, Receive,
    Reply, Session, Tag, Technology, Told, Trouble,
};

/// How long a reader waits for a card to answer while it chooses. A card answers after 1172 or 1236 cycles. Momentum
/// waits 1172 and lets its driver add 500.
pub const ANSWER: Cycles = Cycles(1672);

const WAKE_NEW: u8 = 0x26;
const WAKE_ALL: u8 = 0x52;
/// The question for each part of the number.
const CHOOSE: [u8; 3] = [0x93, 0x95, 0x97];
const HALT: [u8; 2] = [0x50, 0x00];
/// Stands in front of a part of the number that is not the last one.
const MORE: u8 = 0x88;
/// A part of the number, and the byte that checks it.
const PART: usize = 5;

/// The number of a card, in one of the three lengths that there are.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Stays)]
pub enum Uid {
    Four([u8; 4]),
    Seven([u8; 7]),
    Ten([u8; 10]),
}

/// Who a card of type A says it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Identity {
    pub uid: Uid,
    /// As people and files write it, with the high byte first. Over the air, the low one comes first.
    pub atqa: [u8; 2],
    pub sak: u8,
}

impl Uid {
    pub fn new(bytes: &[u8]) -> Option<Self> {
        if let Ok(bytes) = bytes.try_into() {
            Some(Self::Four(bytes))
        } else if let Ok(bytes) = bytes.try_into() {
            Some(Self::Seven(bytes))
        } else {
            bytes.try_into().ok().map(Self::Ten)
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Four(bytes) => bytes,
            Self::Seven(bytes) => bytes,
            Self::Ten(bytes) => bytes,
        }
    }

    /// Whether the card makes up a new number each time it gets a field, as phones and passports do.
    pub fn is_random(&self) -> bool {
        matches!(self, Self::Four([0x08, ..]))
    }

    /// The four bytes that go over the air at a level, and whether another level comes after it.
    fn part(&self, level: usize) -> Option<([u8; 4], bool)> {
        let bytes = self.bytes();
        let start = level * 3;
        let is_last = start + 4 == bytes.len();
        match *bytes.get(start..start + if is_last { 4 } else { 3 })? {
            [a, b, c, d] => Some(([a, b, c, d], false)),
            [a, b, c] => Some(([MORE, a, b, c], true)),
            _ => None,
        }
    }
}

impl Identity {
    /// Whether it says that it talks ISO14443-4.
    pub fn has_blocks(&self) -> bool {
        self.sak & 0x20 != 0
    }

    /// Its part of a file.
    pub fn lines<K: From<&'static str>>(&self) -> impl Iterator<Item = Line<'_, K>> {
        [
            Line::Comment("ISO14443-3A specific data"),
            Line::Field(K::from("ATQA"), Data::Bytes(&self.atqa)),
            Line::Field(K::from("SAK"), Data::Bytes(slice::from_ref(&self.sak))),
        ]
        .into_iter()
    }
}

/// Reads the number of a card.
pub type Reader<D> = Session<Choosing, D>;

impl<D: Dialog<Identity>> Reader<D> {
    /// Whether other cards are there too. Then the ATQA can be a mix of all of them.
    pub fn is_crowded(&self) -> bool {
        self.choosing().is_crowded
    }
}

/// How a reader chooses a card of type A, also when there are several.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
    /// The number of the card from before. Where cards differ, this one shows the way.
    before: Option<Uid>,
    atqa: [u8; 2],
    is_crowded: bool,
    level: usize,
    /// What is known of the part of this level.
    part: Frame,
    uid: Bytes<10>,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    /// The card from before can still be listening to its family. It would take the next question for a mistake and stay
    /// silent, while others answer it.
    Halt,
    /// A card whose answer got lost takes the first question for a mistake, and only hears the second.
    #[default]
    Wake,
    WakeAgain,
    Ask,
    Choose,
}

impl Choosing {
    /// Which cards to go on with when they differ in the next bit.
    fn way(&self) -> bool {
        let at = self.part.bits();
        let part = self.before.and_then(|uid| uid.part(self.level));
        part.and_then(|(bytes, _)| bytes.get(at / 8).copied()).is_none_or(|byte| byte >> (at % 8) & 1 != 0)
    }

    fn read(&mut self, heard: Heard<'_>) -> Result<Choice<Identity>, Trouble> {
        let frame = match heard {
            Heard::Frame(frame) | Heard::Collision { frame, .. } => frame,
            Heard::Broken => return Err(Trouble::Damaged),
            Heard::Silence => return Err(Trouble::Silent),
        };
        match self.stage {
            Stage::Halt | Stage::Wake | Stage::WakeAgain => {
                self.is_crowded = matches!(heard, Heard::Collision { .. });
                self.atqa = match *frame.bytes() {
                    [low, high] => [high, low],
                    // The radio may stop at the first bit that differs.
                    [low] if self.is_crowded => [0, low],
                    [] if self.is_crowded => [0, 0],
                    _ => return Err(Trouble::Unexpected),
                };
                self.stage = Stage::Ask;
            }
            Stage::Ask => {
                let known = match heard {
                    Heard::Collision { at, .. } => at,
                    _ => frame.bits(),
                };
                (0..known).filter_map(|at| frame.bit(at)).for_each(|bit| self.part.push_bit(bit));
                if let Heard::Collision { .. } = heard {
                    self.is_crowded = true;
                    self.part.push_bit(self.way());
                    // The last byte only differs when something before it did.
                    return if self.part.bits() <= 32 { Ok(Choice::GoOn) } else { Err(Trouble::Damaged) };
                }
                let part: &[u8; PART] = self.part.bytes().try_into().map_err(|_| Trouble::Unexpected)?;
                if !self.part.is_whole() || part.iter().fold(0, |sum, byte| sum ^ byte) != 0 {
                    return Err(Trouble::Damaged);
                }
                self.stage = Stage::Choose;
            }
            Stage::Choose => {
                let answer = frame.checked(Checksum::A).ok_or(Trouble::Damaged)?;
                let &[sak] = answer else { return Err(Trouble::Unexpected) };
                match self.part.bytes() {
                    [MORE, bytes @ .., _] => {
                        self.uid.extend(bytes);
                        self.level += 1;
                        self.part.clear();
                        self.stage = Stage::Ask;
                        if self.level == CHOOSE.len() {
                            return Err(Trouble::Unexpected);
                        }
                    }
                    [bytes @ .., _] => {
                        self.uid.extend(bytes);
                        let uid = Uid::new(&self.uid).ok_or(Trouble::Unexpected)?;
                        return Ok(Choice::Chosen(Identity { uid, atqa: self.atqa, sak }));
                    }
                    [] => return Err(Trouble::Unexpected),
                }
            }
        }
        Ok(Choice::GoOn)
    }
}

impl crate::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::A;
    const CHECKSUM: Checksum = Checksum::A;
    const WARM_UP: Cycles = Cycles::micros(5000);
    const AFTER_ANSWER: Cycles = Cycles(1620);
    const AFTER_SILENCE: Cycles = Cycles::micros(1100);

    type Identity = Identity;

    fn again(before: &Identity, was_off: bool) -> Self {
        let stage = if was_off { Stage::Wake } else { Stage::Halt };
        Self { stage, before: Some(before.uid), ..Self::default() }
    }

    fn ask(&mut self, question: &mut Frame) -> Listen {
        let receive = match self.stage {
            Stage::Halt => {
                question.extend(&HALT);
                question.push_checksum(Checksum::A);
                Receive::Checked
            }
            Stage::Wake | Stage::WakeAgain => {
                question.push_bits(WAKE_ALL, 7);
                Receive::Collisions
            }
            Stage::Ask => {
                let known = self.part.bits();
                question.extend(&[CHOOSE[self.level], sent_until(known)]);
                (0..known).filter_map(|at| self.part.bit(at)).for_each(|bit| question.push_bit(bit));
                Receive::Collisions
            }
            Stage::Choose => {
                question.extend(&[CHOOSE[self.level], 0x70]);
                question.extend(self.part.bytes());
                question.push_checksum(Checksum::A);
                Receive::Checked
            }
        };
        Listen { within: ANSWER, receive }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        match (self.stage, heard) {
            // No answer means yes. Any other one changes nothing.
            (Stage::Halt, _) => {
                self.stage = Stage::Wake;
                Choice::GoOn
            }
            (Stage::Wake, Heard::Silence) => {
                self.stage = Stage::WakeAgain;
                Choice::GoOn
            }
            (Stage::WakeAgain, Heard::Silence) => Choice::Failed(Trouble::Gone),
            _ => self.read(heard).unwrap_or_else(Choice::Failed),
        }
    }

    fn is_same(before: &Identity, now: &Identity, was_off: bool) -> bool {
        // Nobody can tell two phones apart that both made up a new number.
        before.uid == now.uid || was_off && before.uid.is_random() && now.uid.is_random()
    }
}

/// How a question for the number says how much of it the reader has: the whole bytes, with the two of the question, and
/// the bits after them.
fn sent_until(known: usize) -> u8 {
    (0x20 + known / 8 * 0x10 + known % 8) as u8
}

/// When a card starts to answer, after the end of what it heard. It depends on the last bit that the reader sent, which
/// is the parity bit when the frame ends with a whole byte.
pub fn answer_after(heard: &Frame) -> Cycles {
    let last = heard.bits().saturating_sub(1);
    let bit = if heard.is_whole() { heard.parity(last / 8) } else { heard.bit(last) };
    Cycles(if bit == Some(true) { 1236 } else { 1172 })
}

/// A card of type A, that lets itself be chosen and then gives the word to its family.
///
/// The chip of the Flipper can do the first part by itself, and then says so with [`Card::chosen`]. It has no room for a
/// number of 10 bytes: then, all of it is done here.
#[derive(Debug)]
pub struct Chip<T> {
    course: Course,
    tag: T,
}

/// All of a card but its family, so that the chip has this code once and not once for each of them.
#[derive(Debug)]
struct Course {
    identity: Identity,
    state: State,
    /// A card that was sent to sleep only wakes for the reader who asks for all.
    is_asleep: bool,
    answer: Frame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// It was woken, and waits for its number to be asked for at this level.
    Ready(usize),
    Chosen,
}

impl<T: Tag> Chip<T> {
    pub const fn new(identity: Identity, tag: T) -> Self {
        Self { course: Course { identity, state: State::Idle, is_asleep: false, answer: Frame::new() }, tag }
    }

    pub fn tag(&self) -> &T {
        &self.tag
    }

    pub fn tag_mut(&mut self) -> &mut T {
        &mut self.tag
    }

    /// Whether a reader chose it, and is still talking to it.
    pub fn is_chosen(&self) -> bool {
        self.course.state == State::Chosen
    }
}

impl Course {
    /// The questions that choose a card. None is when it does not feel meant.
    fn choose(&mut self, frame: &Frame, tag: &mut dyn Tag) -> Option<Reaction> {
        let State::Ready(level) = self.state else {
            let is_for_me = match frame.bytes() {
                [WAKE_ALL] => true,
                [WAKE_NEW] => !self.is_asleep,
                _ => false,
            };
            if !is_for_me || frame.bits() != 7 {
                return None;
            }
            self.state = State::Ready(0);
            let [high, low] = self.identity.atqa;
            self.answer.extend(&[low, high]);
            return Some(BITS);
        };
        let (part, has_more) = self.identity.uid.part(level)?;
        let mut whole = Frame::new();
        whole.extend(&part);
        whole.push(part.iter().fold(0, |sum, byte| sum ^ byte));

        let [choose, count, ..] = frame.bytes() else { return None };
        if *choose != CHOOSE[level] {
            return None;
        }
        if *count == 0x70 {
            if frame.checked(Checksum::A)?.get(2..)? != whole.bytes() {
                return None;
            }
            self.answer.push(if has_more { 0x04 } else { self.identity.sak });
            self.state = if has_more { State::Ready(level + 1) } else { State::Chosen };
            if !has_more {
                tag.chosen(Chosen::A);
            }
            return Some(Reaction::ANSWER);
        }
        let known = frame.bits().checked_sub(16)?;
        let is_mine = (0..known).all(|at| frame.bit(16 + at) == whole.bit(at));
        if !is_mine || *count != sent_until(known) {
            return None;
        }
        (known..PART * 8).filter_map(|at| whole.bit(at)).for_each(|bit| self.answer.push_bit(bit));
        Some(BITS)
    }

    fn heard(&mut self, frame: &Frame, tag: &mut dyn Tag) -> Reply<'_> {
        self.answer.clear();
        let reaction = if self.state != State::Chosen && frame.has_own_parity() {
            Reaction::Silence
        } else if self.state != State::Chosen {
            self.choose(frame, tag).unwrap_or_else(|| {
                self.state = State::Idle;
                Reaction::Silence
            })
        } else {
            let hears = tag.hears();
            let told = if hears == Hears::Raw { Told::Raw(frame) } else { Told::new(frame, Checksum::A) };
            match told {
                told if hears == Hears::Blocks => tag.told(told, &mut self.answer),
                Told::Checked(bytes) if *bytes == HALT => Reaction::Sleep,
                Told::Raw(frame) if frame.bits() == 7 && matches!(frame.bytes(), [WAKE_ALL | WAKE_NEW]) => {
                    self.state = State::Idle;
                    Reaction::Silence
                }
                told => tag.told(told, &mut self.answer),
            }
        };
        if let Reaction::Sleep | Reaction::Send { is_last: true, .. } = reaction {
            self.state = State::Idle;
            self.is_asleep = true;
        }
        reply(&mut self.answer, reaction, Checksum::A, answer_after(frame))
    }
}

/// Bits with no checksum.
const BITS: Reaction = Reaction::Send { has_checksum: false, is_last: false };

impl<T: Tag> Card for Chip<T> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.course.heard(frame, &mut self.tag)
    }

    fn chosen(&mut self) {
        self.course.state = State::Chosen;
        self.tag.chosen(Chosen::A);
    }

    fn stir(&mut self, random: u64) {
        self.tag.stir(random);
    }

    fn field_lost(&mut self) {
        self.course.state = State::Idle;
        self.course.is_asleep = false;
        self.tag.field_lost();
    }
}

/// Reads the part of a file that every card of type A has.
#[derive(Default, Debug)]
pub struct Loading {
    version: u32,
    uid: Option<Uid>,
    atqa: Option<[u8; 2]>,
    sak: Option<u8>,
}

impl Loading {
    /// What the file says, when it is all there.
    pub fn identity(&self) -> Option<Identity> {
        Some(Identity { uid: self.uid?, atqa: self.atqa?, sak: self.sak? })
    }
}

impl Load for Loading {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self = Self { version: head.version, uid: Uid::new(&head.uid), atqa: None, sak: None };
        if self.uid.is_some() { Ok(()) } else { Err(Fault::OutOfRange) }
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        match field.key {
            "ATQA" if self.atqa.is_none() => {
                let [first, second] = field.value.bytes().all()?;
                // Version 2 has them as they come over the air.
                self.atqa = Some(if self.version > 2 { [first, second] } else { [second, first] });
            }
            "SAK" if self.sak.is_none() => self.sak = Some(field.value.bytes().one()?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        match (self.atqa, self.sak) {
            (None, _) => Err(Fault::Missing("ATQA")),
            (_, None) => Err(Fault::Missing("SAK")),
            _ => Ok(()),
        }
    }
}

/// The card that is only a number.
impl Stored for Identity {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Iso14443_3a
    }

    fn uid(&self) -> &[u8] {
        self.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.lines()
    }
}
