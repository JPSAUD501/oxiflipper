// SPDX-License-Identifier: GPL-3.0-only

//! ISO14443-3 type B: how a reader chooses one card, and the card that lets itself be chosen.

use oxiflipper_files::{Data, Error, Fault, Line, Part};

use crate::file::{Head, Load, Stored};
use crate::tag::reply;
use crate::{
    Card, Checksum, Choice, Chosen, Cycles, Frame, Heard, Listen, Protocol, Reaction, Receive, Reply, Session, Tag,
    Technology, Told, Trouble,
};

const ASK: u8 = 0x05;
/// The first byte of the answer that says who a card is.
const ASK_ANSWER: u8 = 0x50;
const HALT: u8 = 0x50;
const CHOOSE: u8 = 0x1D;
/// Asks sleeping cards too.
const ALL: u8 = 0x08;
/// How many times cards can speak one after the other, when they do not come through together. The question says it as a
/// power of two.
const SLOTS: u8 = 4;
/// How many rounds of turns there are. Two cards take the same turn once in four times.
const ROUNDS: u8 = 8;
/// In how many rounds only others have to speak until the card from before counts as absent. One answer can get lost.
const ABSENT: u8 = 3;
/// How long a card has to say who it is. The NFC Forum gives it 7680 cycles, and Momentum this.
const ANSWER: Cycles = Cycles(9000);
/// We take frames of 256 bytes, at 106 kbit/s.
const LONGEST: u8 = 0x08;

/// Who a card of type B says it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    /// The number of the card. Many make up a new one each time they get a field.
    pub uid: [u8; 4],
    /// What the card is for.
    pub application: [u8; 4],
    /// How it talks: the bit rates, then the longest frame and the protocol, then the waiting time and the options.
    pub protocol: [u8; 3],
}

impl Identity {
    /// Whether it says that it talks ISO14443-4.
    pub fn has_blocks(&self) -> bool {
        self.protocol[1] & 0x0F == 1
    }

    /// Its part of a file.
    pub fn lines<K: From<&'static str>>(&self) -> impl Iterator<Item = Line<'_, K>> {
        [
            Line::Comment("ISO14443-3B specific data"),
            Line::Field(K::from("Application data"), Data::Bytes(&self.application)),
            Line::Field(K::from("Protocol info"), Data::Bytes(&self.protocol)),
        ]
        .into_iter()
    }
}

/// Reads the number of a card.
pub type Reader<D> = Session<Choosing, D>;

/// How a reader chooses a card of type B.
///
/// It asks all at once. When what comes back is broken, there may be several, so it asks them to take turns, and chooses
/// the first one that it hears well. When it looks for the card from before, it lets others pass until it is sure that
/// this one does not speak.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
    /// The card from before, and whether it lost the field.
    before: Option<(Identity, bool)>,
    /// Who else spoke in this round: the card from before with a new number, or another one.
    other: Option<Identity>,
    /// Whether something in this round was broken, which can have been the card from before.
    is_broken: bool,
    rounds: u8,
    /// In how many of the rounds the card from before was not there.
    absent: u8,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    #[default]
    Ask,
    /// Whoever chose this turn may speak.
    Turn(u8),
    Choose(Identity),
}

impl Choosing {
    /// A card said who it is.
    fn met(&mut self, card: Identity) -> Choice<Identity> {
        match self.before {
            Some((before, was_off)) if before.uid != card.uid => {
                if self.other.is_none() || <Self as crate::Choosing>::is_same(&before, &card, was_off) {
                    self.other = Some(card);
                }
                self.go_on()
            }
            _ => {
                self.stage = Stage::Choose(card);
                Choice::GoOn
            }
        }
    }

    /// Gives the next one its turn.
    fn go_on(&mut self) -> Choice<Identity> {
        let next = if let Stage::Turn(turn) = self.stage { turn + 1 } else { 0 };
        self.stage = Stage::Turn(next % SLOTS);
        if next < SLOTS {
            return Choice::GoOn;
        }
        let was_broken = core::mem::take(&mut self.is_broken);
        if let Some(other) = self.other.take().filter(|_| !was_broken) {
            self.absent += 1;
            if self.absent == ABSENT {
                self.stage = Stage::Choose(other);
                return Choice::GoOn;
            }
        }
        self.rounds += 1;
        if self.rounds < ROUNDS { Choice::GoOn } else { Choice::Failed(Trouble::Damaged) }
    }
}

impl crate::Choosing for Choosing {
    const TECHNOLOGY: Technology = Technology::B;
    const CHECKSUM: Checksum = Checksum::B;
    const WARM_UP: Cycles = Cycles::micros(5000);
    const AFTER_ANSWER: Cycles = Cycles(9000);
    const AFTER_SILENCE: Cycles = Cycles::micros(1280);

    type Identity = Identity;

    fn again(before: &Identity, was_off: bool) -> Self {
        Self { before: Some((*before, was_off)), ..Self::default() }
    }

    fn ask(&mut self, question: &mut Frame) -> Listen {
        let within = match self.stage {
            Stage::Ask => {
                question.extend(&[ASK, 0x00, ALL]);
                ANSWER
            }
            Stage::Turn(0) => {
                question.extend(&[ASK, 0x00, ALL | SLOTS.ilog2() as u8]);
                ANSWER
            }
            Stage::Turn(turn) => {
                question.push(turn << 4 | ASK);
                ANSWER
            }
            Stage::Choose(card) => {
                question.push(CHOOSE);
                question.extend(&card.uid);
                // It keeps its usual delays, and talks ISO14443-4 as card 0.
                question.extend(&[0x00, LONGEST, 0x01, 0x00]);
                crate::blocks::wait(card.protocol[2] >> 4)
            }
        };
        question.push_checksum(Checksum::B);
        Listen { within, receive: Receive::Checked }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        let answer = match heard {
            Heard::Frame(frame) => frame.checked(Checksum::B),
            _ => None,
        };
        match (self.stage, answer) {
            // Some cards have one byte more, about pauses that we do not need to know.
            (Stage::Ask | Stage::Turn(_), Some(&[ASK_ANSWER, a, b, c, d, e, f, g, h, i, j, k, ref more @ ..]))
                if more.len() <= 1 =>
            {
                self.met(Identity { uid: [a, b, c, d], application: [e, f, g, h], protocol: [i, j, k] })
            }
            (Stage::Ask | Stage::Turn(_), Some(_)) => Choice::Failed(Trouble::Unexpected),
            (Stage::Ask, None) if matches!(heard, Heard::Silence) => Choice::Failed(Trouble::Gone),
            (Stage::Ask, None) => self.go_on(),
            (Stage::Turn(_), None) => {
                self.is_broken |= !matches!(heard, Heard::Silence);
                self.go_on()
            }
            // The other half of the byte says how long a chain of blocks the card takes.
            (Stage::Choose(card), Some(&[number, ..])) if number & 0x0F == 0 => Choice::Chosen(card),
            (Stage::Choose(_), Some(_)) => Choice::Failed(Trouble::Unexpected),
            (Stage::Choose(_), None) => Choice::Failed(match heard {
                Heard::Silence => Trouble::Silent,
                _ => Trouble::Damaged,
            }),
        }
    }

    fn is_same(before: &Identity, now: &Identity, was_off: bool) -> bool {
        // Nobody can tell a number that is made up from one that is not.
        before.uid == now.uid || was_off && before.application == now.application && before.protocol == now.protocol
    }
}

/// When a card starts to answer: the least that the standard has, which is 64 cycles of its own carrier.
const ANSWER_AFTER: Cycles = Cycles(64 * 16);

/// A card of type B, that lets itself be chosen and then gives the word to its family.
///
/// The chip of the Flipper has no mode for it, and Momentum none either.
///
/// A reader can ask for the cards of one kind of application only, such as transport. This card stays silent then, and
/// answers who asks for all.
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
    /// How many times it was asked. With its number, it makes the turn that it takes, so that two cards do not take the
    /// same one every time.
    asked: u8,
    answer: Frame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// It will say who it is when this turn comes.
    Waiting(u8),
    /// It said who it is.
    Ready,
    Chosen,
    /// Only the question for all wakes it.
    Asleep,
}

impl<T: Tag> Chip<T> {
    pub const fn new(identity: Identity, tag: T) -> Self {
        Self { course: Course { identity, state: State::Idle, asked: 0, answer: Frame::new() }, tag }
    }

    pub fn tag(&self) -> &T {
        &self.tag
    }
}

impl Course {
    fn introduce(&mut self) -> Reaction {
        self.answer.push(ASK_ANSWER);
        self.answer.extend(&self.identity.uid);
        self.answer.extend(&self.identity.application);
        self.answer.extend(&self.identity.protocol);
        self.state = State::Ready;
        Reaction::ANSWER
    }

    fn choose(&mut self, question: &[u8], tag: &mut dyn Tag) -> Reaction {
        let uid = self.identity.uid;
        match *question {
            [ASK, 0x00, options] if self.state != State::Asleep || options & ALL != 0 => {
                self.asked = self.asked.wrapping_add(1);
                // Two numbers that differ in any way go different ways from one time to the next.
                let seed = u32::from_be_bytes(uid).wrapping_add(u32::from(self.asked).wrapping_mul(0x9E37_79B9));
                let chance = (seed ^ seed >> 15).wrapping_mul(seed | 1) >> 28;
                match chance as u8 & ((1 << (options & 0x07).min(4)) - 1) {
                    0 => self.introduce(),
                    turn => {
                        self.state = State::Waiting(turn);
                        Reaction::Silence
                    }
                }
            }
            [turn] if self.state == State::Waiting(turn >> 4) && turn & 0x0F == ASK => self.introduce(),
            [CHOOSE, a, b, c, d, _, longest, _, number, ..] if [a, b, c, d] == uid && self.state == State::Ready => {
                self.state = State::Chosen;
                let number = number & 0x0F;
                tag.chosen(Chosen::B { longest: crate::blocks::longest(longest & 0x0F), number });
                self.answer.push(number);
                Reaction::ANSWER
            }
            [HALT, a, b, c, d] if [a, b, c, d] == uid && self.state == State::Ready => {
                self.state = State::Asleep;
                self.answer.push(0);
                Reaction::Send { has_checksum: true, is_last: true }
            }
            _ => Reaction::Silence,
        }
    }

    fn heard(&mut self, frame: &Frame, tag: &mut dyn Tag) -> Reply<'_> {
        self.answer.clear();
        let reaction = match Told::new(frame, Checksum::B) {
            told if self.state == State::Chosen => tag.told(told, &mut self.answer),
            Told::Checked(question) => self.choose(question, tag),
            _ => Reaction::Silence,
        };
        if let Reaction::Sleep | Reaction::Send { is_last: true, .. } = reaction {
            self.state = State::Asleep;
        }
        reply(&mut self.answer, reaction, Checksum::B, ANSWER_AFTER)
    }
}

impl<T: Tag> Card for Chip<T> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.course.heard(frame, &mut self.tag)
    }

    fn field_lost(&mut self) {
        self.course.state = State::Idle;
        self.tag.field_lost();
    }
}

/// Reads the part of a file that every card of type B has.
#[derive(Default, Debug)]
pub struct Loading {
    uid: Option<[u8; 4]>,
    application: Option<[u8; 4]>,
    protocol: Option<[u8; 3]>,
}

impl Loading {
    /// What the file says, when it is all there.
    pub fn identity(&self) -> Option<Identity> {
        Some(Identity { uid: self.uid?, application: self.application?, protocol: self.protocol? })
    }
}

impl Load for Loading {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self = Self { uid: head.uid[..].try_into().ok(), ..Self::default() };
        if self.uid.is_some() { Ok(()) } else { Err(Fault::OutOfRange) }
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        match field.key {
            "Application data" if self.application.is_none() => self.application = Some(field.value.bytes().all()?),
            "Protocol info" if self.protocol.is_none() => self.protocol = Some(field.value.bytes().all()?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        match (self.application, self.protocol) {
            (None, _) => Err(Fault::Missing("Application data")),
            (_, None) => Err(Fault::Missing("Protocol info")),
            _ => Ok(()),
        }
    }
}

/// The card that is only a number.
impl Stored for Identity {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Iso14443_3b
    }

    fn uid(&self) -> &[u8] {
        &self.uid
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.lines()
    }
}
