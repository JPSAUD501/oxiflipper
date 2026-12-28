// SPDX-License-Identifier: GPL-3.0-only

//! ISO14443-3 type B: how a reader chooses one card, and the card that lets itself be chosen.

use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_stays::Stays;

use crate::file::{Head, Load, Stored};
use crate::tag::reply;
use crate::{
    Card, Checksum, Choice, Chosen, Cycles, Frame, Heard, Listen, Protocol, Rates, Reaction, Receive, Reply, Session,
    Tag, Technology, Terms, Told, Trouble, terms,
};

const ASK: u8 = 0x05;
/// The first byte of the answer that says who a card is.
const ASK_ANSWER: u8 = 0x50;
const HALT: u8 = 0x50;
const CHOOSE: u8 = 0x1D;
/// Asks sleeping cards too.
const ALL: u8 = 0x08;
/// How many turns there are in a round. The question says it as a power of two. With two, a card that only knows the first
/// turn is heard soon too.
const TURNS: u8 = 2;
/// How many rounds of turns there are. In one of two, two cards do not get in each other's way.
const ROUNDS: u8 = 16;
/// How often the card from before has to be called by its number until it counts as absent. A call can get lost, and so can
/// the answer.
const CALLS: u8 = 4;
/// How long a card has to say who it is. The NFC Forum gives it 7680 cycles, and Momentum this.
const ANSWER: Cycles = Cycles(9000);
/// We take frames of 256 bytes, at 106 kbit/s.
const LONGEST: u8 = 0x08;

/// Who a card of type B says it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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

    /// How one may talk to it.
    pub fn terms(&self) -> Terms {
        let [rates, longest, wait] = self.protocol;
        Terms {
            longest: terms::longest(longest >> 4),
            wait: terms::wait(wait >> 4),
            rates: Rates::new(rates),
            takes_numbers: wait & 0x01 != 0,
            takes_addresses: wait & 0x02 != 0,
        }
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
/// The standard has several kinds of card (ISO/IEC 14443-3, 7.6 to 7.9):
///
/// - It takes the turn that chance gave it, or it only speaks when that is the first one, or it says nothing at all when
///   cards are asked to take turns.
/// - Its number stays, or it makes up a new one when it gets a field. By the edition of 2001, also when it wakes from sleep.
/// - It says who it is in 12 bytes, or in 13.
///
/// What all of them do is to answer when they are asked all at once, and to hear their own number. So nothing else is needed
/// for a card that is alone, and none for one whose number is known:
///
/// 1. The card from before is called by its number, which sends it to sleep. Others do not hear that, whatever they say
///    in between. When it answers, it is woken and chosen by the same number.
/// 2. When it never answers, its number is gone. Then any card is right that can be the same one with a new number.
///    Without a card from before, any card is.
/// 3. One that answers alone is found. When several do, they take turns until one of the right ones is heard. One that is
///    surely wrong is sent to sleep, and leaves the word to those that take no turns.
///
/// Several cards that take no turns and have numbers that nobody knows cannot be told apart, by any reader. And one whose
/// number changes when it wakes, but not when it gets a field, is not found again next to another card. The standard does not
/// allow that any more.
#[derive(Default, Debug)]
pub struct Choosing {
    stage: Stage,
    /// The card from before, and whether it lost the field.
    before: Option<(Identity, bool)>,
    /// How often that one was called in vain.
    calls: u8,
    rounds: u8,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    /// All may speak at once.
    #[default]
    Ask,
    /// Whoever chose this turn may speak.
    Turn(u8),
    /// This card goes to sleep, and only this one answers.
    Halt(Identity),
    /// The card from before is there, and asleep.
    Wake(Identity),
    Choose(Identity),
}

impl Choosing {
    /// The card from before, as long as it can still have its number.
    fn known(&self) -> Option<Identity> {
        self.before.filter(|_| self.calls < CALLS).map(|(before, _)| before)
    }

    /// Whether it can be the card from before, whose number is gone.
    fn is_right(&self, card: &Identity) -> bool {
        self.before.is_none_or(|(before, was_off)| <Self as crate::Choosing>::is_same(&before, card, was_off))
    }

    /// What comes after all were asked at once. None is when what came back is broken, because there are several or because
    /// the air is bad.
    fn asked(&mut self, card: Option<Identity>) -> Result<Stage, Trouble> {
        match (self.known(), card) {
            (Some(known), Some(card)) if card.uid == known.uid => Ok(Stage::Choose(card)),
            (Some(known), _) => Ok(Stage::Halt(known)),
            (None, Some(card)) if self.is_right(&card) => Ok(Stage::Choose(card)),
            (None, Some(_)) => Err(Trouble::OtherCard),
            (None, None) if self.rounds == ROUNDS => Err(Trouble::Damaged),
            (None, None) => {
                self.rounds += 1;
                Ok(Stage::Turn(0))
            }
        }
    }

    /// What comes after a card was sent to sleep.
    fn halted(&mut self, card: Identity, is_asleep: bool) -> Result<Stage, Trouble> {
        match self.before {
            Some(_) if self.known().is_none() => Ok(Stage::Ask),
            _ if is_asleep => Ok(Stage::Wake(card)),
            // It still has its number, so it is listening to its family and hears nothing else.
            Some((_, false)) => Err(Trouble::Silent),
            _ => {
                self.calls += 1;
                Ok(Stage::Ask)
            }
        }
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
        // Those that are surely wrong stay asleep.
        let who = if self.before.is_none() || self.known().is_some() { ALL } else { 0 };
        let within = match self.stage {
            Stage::Ask | Stage::Wake(_) => {
                question.extend(&[ASK, 0x00, who]);
                ANSWER
            }
            Stage::Turn(0) => {
                question.extend(&[ASK, 0x00, who | TURNS.ilog2() as u8]);
                ANSWER
            }
            Stage::Turn(turn) => {
                question.push(turn << 4 | ASK);
                ANSWER
            }
            Stage::Halt(card) => {
                question.push(HALT);
                question.extend(&card.uid);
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
        let card = match (self.stage, answer) {
            // Some cards have one byte more, about pauses that we do not need to know.
            (Stage::Ask | Stage::Turn(_), Some(&[ASK_ANSWER, a, b, c, d, e, f, g, h, i, j, k, ref more @ ..]))
                if more.len() <= 1 =>
            {
                Some(Identity { uid: [a, b, c, d], application: [e, f, g, h], protocol: [i, j, k] })
            }
            (Stage::Ask | Stage::Turn(_), Some(_)) => return Choice::Failed(Trouble::Unexpected),
            _ => None,
        };
        let is_silent = matches!(heard, Heard::Silence);
        let next = match self.stage {
            Stage::Ask if is_silent => Err(Trouble::Gone),
            Stage::Ask => self.asked(card),
            Stage::Turn(turn) => Ok(match card {
                Some(card) if self.is_right(&card) => Stage::Choose(card),
                Some(card) => Stage::Halt(card),
                None if turn + 1 < TURNS => Stage::Turn(turn + 1),
                None => Stage::Ask,
            }),
            Stage::Halt(card) => self.halted(card, answer == Some(&[0x00])),
            // Others can have answered too, or instead. That changes nothing for the number.
            Stage::Wake(card) => Ok(Stage::Choose(card)),
            Stage::Choose(card) => match answer {
                // The other half of the byte says how long a chain of blocks the card takes.
                Some(&[number, ..]) if number & 0x0F == 0 => return Choice::Chosen(card),
                Some(_) => Err(Trouble::Unexpected),
                None if is_silent => Err(Trouble::Silent),
                None => Err(Trouble::Damaged),
            },
        };
        match next {
            Ok(stage) => {
                self.stage = stage;
                Choice::GoOn
            }
            Err(trouble) => Choice::Failed(trouble),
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

    fn stir(&mut self, random: u64) {
        self.tag.stir(random);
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
