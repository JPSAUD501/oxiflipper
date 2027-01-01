// SPDX-License-Identifier: GPL-3.0-only

//! ISO14443-4: messages of any length over frames that can get lost, the same for type A and type B.
//!
//! A message goes in blocks that are numbered 0 and 1 in turn. So who hears nothing, or hears something broken, asks for
//! the last block once more, and nobody carries out a command twice. [`Asking`] is the reader and [`Answering`] the card.

use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_stays::Stays;

use crate::file::{Head, Load, Stored, bytes};
use crate::frame::LONGEST_FRAME;
use crate::{
    Ask, Bytes, Chosen, Cycles, Dialog, Frame, Hears, Protocol, Question, Rates, Reaction, Tag, Terms, Told, Trouble,
    a, b, terms,
};

/// The longest command or answer: 255 bytes with a head of 5, and 256 bytes with a status of 2.
pub const LONGEST_MESSAGE: usize = 264;

pub type Message = Bytes<LONGEST_MESSAGE>;

/// Asks a card of type A how it talks. Our side is that we take frames of 256 bytes, and that it is card number 0.
const INTRODUCE: u8 = 0xE0;
const OURSELVES: u8 = 0x80;
const RATES: u8 = 0xD0;

/// The first byte of a block says what it is. These are the bits that are the same in all of each kind.
const INFORMATION: u8 = 0x02;
const RECEIVED: u8 = 0xA2;
const END: u8 = 0xC2;
const WAIT: u8 = 0xF2;

/// In a block with information, more of the message comes after it. In [`RECEIVED`], it was not received.
const MORE: u8 = 0x10;
const HAS_NUMBER: u8 = 0x08;
const HAS_ADDRESS: u8 = 0x04;

/// The first byte of a block, and the checksum after it.
const AROUND: usize = 3;

/// How long a card has to introduce itself or to say goodbye. The NFC Forum gives it this, and ST's library too.
/// Momentum gives up after 40,000.
const INTRODUCTION: Cycles = Cycles(71_680);
/// The most that a card can ask for in one go: 5 seconds.
const LONGEST_WAIT: u32 = 4096 << 14;
/// What a reader gives a card more than the card asks for. ST's library has it from the NFC Forum (Digital 2.0, B.10).
const MARGIN: Cycles = Cycles(49_152);
/// A card may ask for this many times its usual wait.
const MOST_TIMES: u8 = 59;

/// How often the same block is asked for, the first time counted.
const TRIES: u8 = 4;

/// The longest frame, checksum included, that a card or a reader takes when it gives this code. We never send one that is
/// longer than 256 bytes.
pub(crate) fn longest(code: u8) -> usize {
    terms::longest(code).min(LONGEST_FRAME)
}

/// How long we give a card to answer when it gives this code.
pub(crate) fn wait(code: u8) -> Cycles {
    terms::wait(code).plus(MARGIN)
}

/// How a card of type A says it talks: the Answer To Select, without the length in front of it.
///
/// One that says nothing at all is a card that is happy with everything as it is.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Ats {
    bytes: Bytes<{ Ats::LONGEST }>,
}

impl Ats {
    /// The standard lets it fill a frame. No card is known to need a fourth of that.
    pub const LONGEST: usize = 64;

    /// From what a card sends. None is when the length is wrong, or it says less than it promises.
    pub fn new(answer: &[u8]) -> Option<Self> {
        let (length, rest) = answer.split_first()?;
        let mut ats = Self::default();
        ats.bytes.extend(rest);
        (usize::from(*length) == answer.len() && !ats.bytes.is_cut() && ats.is_complete()).then_some(ats)
    }

    fn is_complete(&self) -> bool {
        self.bytes.is_empty() || self.bytes.len() >= self.start_of_history()
    }

    /// Says which of the others are there, and how long a frame can be.
    pub fn t0(&self) -> Option<u8> {
        self.bytes.first().copied()
    }

    /// The bit rates.
    pub fn ta(&self) -> Option<u8> {
        self.optional(0x10)
    }

    /// The waiting times.
    pub fn tb(&self) -> Option<u8> {
        self.optional(0x20)
    }

    /// Whether a block can have a number and an address.
    pub fn tc(&self) -> Option<u8> {
        self.optional(0x40)
    }

    /// Whatever the maker wanted to say.
    pub fn historical(&self) -> &[u8] {
        self.bytes.get(self.start_of_history()..).unwrap_or_default()
    }

    fn optional(&self, flag: u8) -> Option<u8> {
        let t0 = self.t0()?;
        let before = (t0 & 0x70 & (flag - 1)).count_ones() as usize;
        (t0 & flag != 0).then(|| self.bytes[1 + before])
    }

    fn start_of_history(&self) -> usize {
        1 + self.t0().map_or(0, |t0| (t0 & 0x70).count_ones() as usize)
    }

    /// How one may talk to the card. What it leaves out is as the standard says then.
    pub fn terms(&self) -> Terms {
        Terms {
            longest: terms::longest(self.t0().map_or(2, |t0| t0 & 0x0F)),
            wait: terms::wait(self.tb().map_or(4, |tb| tb >> 4)),
            rates: Rates::new(self.ta().unwrap_or_default()),
            takes_numbers: self.takes_numbers(),
            takes_addresses: self.takes_addresses(),
        }
    }

    fn longest(&self) -> usize {
        longest(self.t0().map_or(2, |t0| t0 & 0x0F))
    }

    fn wait(&self) -> Cycles {
        wait(self.tb().map_or(4, |tb| tb >> 4))
    }

    /// How long the card wants to be left alone after this, with what the NFC Forum gives it on top.
    fn pause(&self) -> Cycles {
        match self.tb().unwrap_or_default() & 0x0F {
            0 | 15 => Cycles(0),
            code => Cycles((4096 + 384) << code),
        }
    }

    fn takes_addresses(&self) -> bool {
        self.tc().is_some_and(|tc| tc & 0x01 != 0)
    }

    fn takes_numbers(&self) -> bool {
        self.tc().is_some_and(|tc| tc & 0x02 != 0)
    }

    /// Its part of a file.
    pub fn lines<K: From<&'static str>>(&self) -> impl Iterator<Item = Line<'_, K>> {
        // In the order of the bytes, where one that is not there leaves no hole.
        let keys = [("T0", self.t0()), ("TA(1)", self.ta()), ("TB(1)", self.tb()), ("TC(1)", self.tc())];
        let keys = keys.into_iter().filter(|(_, byte)| byte.is_some());
        let history = self.historical();
        core::iter::once(Line::Comment("ISO14443-4A specific data"))
            .chain(keys.zip(self.bytes.chunks(1)).map(|((key, _), byte)| Line::Field(K::from(key), Data::Bytes(byte))))
            .chain((!history.is_empty()).then(|| Line::Field(K::from(HISTORICAL), Data::Bytes(history))))
    }
}

const HISTORICAL: &str = "T1...Tk";

/// What a family has to say to a card that takes messages.
///
/// The one that only wants to know how the card talks is `()`.
pub trait Talk {
    /// The card is ready, for the first time or once more after a [`Next::Wake`].
    fn chosen(&mut self, card: Introduced<'_>);

    /// Writes the next command into an empty message.
    fn ask(&mut self, command: &mut Message) -> Next;

    /// The answer, put together from as many blocks as it had. After trouble, only [`Next::Wake`] can bring the card back.
    fn told(&mut self, answer: Result<&[u8], Trouble>);
}

/// What is known of a card before the first command.
#[derive(Clone, Copy, Debug)]
pub enum Introduced<'a> {
    A(&'a a::Identity, &'a Ats),
    B(&'a b::Identity),
}

impl Introduced<'_> {
    /// The number of the card. One that makes it up has another one after each [`Next::Wake`] that turns the field off, and
    /// nobody can tell it from the next card.
    pub fn uid(&self) -> &[u8] {
        match self {
            Self::A(card, _) => card.uid.bytes(),
            Self::B(card) => &card.uid,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Send,
    /// Choose the same card again, which forgets what was going on.
    Wake {
        turns_off: bool,
    },
    /// Nothing for now, as [`Ask::Wait`].
    Wait(Cycles),
    Over,
    Fail(Trouble),
}

impl Talk for () {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, _: &mut Message) -> Next {
        Next::Over
    }

    fn told(&mut self, _: Result<&[u8], Trouble>) {}
}

/// The reader's side: takes messages to a card and back, for a family that sees none of it.
#[derive(Debug)]
pub struct Asking<T> {
    course: AskingCourse,
    talk: T,
}

/// All of it but the family, so that the chip has this code once and not once for each of them.
#[derive(Debug)]
struct AskingCourse {
    stage: Stage,
    ats: Ats,
    longest: usize,
    wait: Cycles,
    /// How long the card wants to be left alone before the next block.
    pause: Cycles,
    /// Of the next block, 0 or 1.
    number: u8,
    tries: u8,
    /// What was wrong with the last thing that was heard in those tries. None is when there was nothing at all.
    heard: Option<Trouble>,
    /// First the command, and then the answer.
    message: Message,
    /// Which part of the command goes out now. None is when the answer is coming in.
    part: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Introduce(a::Identity),
    Talk,
    Block(Block),
    Wake { turns_off: bool },
    Failed(Trouble),
}

/// What the reader sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Block {
    /// A part of the command.
    Information,
    /// The last part of the answer came, and there are more.
    Received,
    /// Nothing came that makes sense.
    NotReceived,
    /// The card may take that many times as long.
    Wait(u8),
    End,
}

impl<T: Talk> Asking<T> {
    pub fn new(talk: T) -> Self {
        let course = AskingCourse {
            stage: Stage::Talk,
            ats: Ats::default(),
            longest: 0,
            wait: Cycles(0),
            pause: Cycles(0),
            number: 0,
            tries: 0,
            heard: None,
            message: Message::new(),
            part: None,
        };
        Self { course, talk }
    }

    /// Goes on with the same card and other questions. It is for [`Session::then`](crate::Session::then).
    pub fn then<U: Talk>(self, next: impl FnOnce(T, &Ats) -> U) -> Asking<U> {
        let Self { course, talk } = self;
        let talk = next(talk, &course.ats);
        Asking { course, talk }
    }

    /// How a card of type A said it talks.
    pub fn ats(&self) -> &Ats {
        &self.course.ats
    }

    pub fn talk(&self) -> &T {
        &self.talk
    }

    pub fn into_talk(self) -> T {
        self.talk
    }
}

impl AskingCourse {
    fn start(&mut self, longest: usize, wait: Cycles, pause: Cycles) {
        (self.longest, self.wait, self.pause) = (longest, wait, pause);
        (self.number, self.tries) = (0, 0);
        self.stage = Stage::Talk;
    }

    /// The part of the command that starts here.
    fn part_from(&self, start: usize) -> Option<(usize, usize)> {
        Some((start, self.message.len().min(start + self.longest - AROUND)))
    }

    /// What to do after a block of the card. The trouble is one that asking again can help with.
    fn hear(&mut self, block: &[u8], sent: Block, talk: &mut dyn Talk) -> Result<Stage, Trouble> {
        let (kind, is_even, bytes) = split(block).ok_or(Trouble::Unexpected)?;
        let is_next = is_even == (self.number == 0);
        match (kind, sent) {
            (Kind::End, Block::End) => {
                self.tries = 0;
                Ok(Stage::Wake { turns_off: false })
            }
            (_, Block::End) => Err(Trouble::Unexpected),
            (Kind::Information { has_more }, _) if is_next => {
                match self.part {
                    Some((_, end)) if end < self.message.len() => return Err(Trouble::Unexpected),
                    Some(_) => self.message.clear(),
                    None => {}
                }
                self.part = None;
                self.message.extend(bytes);
                self.number ^= 1;
                self.tries = 0;
                if has_more {
                    return Ok(Stage::Block(Block::Received));
                }
                let is_cut = self.message.is_cut();
                talk.told(if is_cut { Err(Trouble::TooLong) } else { Ok(&self.message[..]) });
                Ok(Stage::Talk)
            }
            // A card never says that it did not receive something, but an emulated one of Momentum does.
            (Kind::Received { .. }, _) => {
                let (_, end) = self.part.ok_or(Trouble::Unexpected)?;
                if is_next && end == self.message.len() {
                    return Err(Trouble::Unexpected);
                }
                if is_next {
                    self.part = self.part_from(end);
                    self.number ^= 1;
                    self.tries = 0;
                } else {
                    self.count(Trouble::Unexpected)?;
                }
                Ok(Stage::Block(Block::Information))
            }
            (Kind::Wait, _) => match bytes {
                [times, ..] if (1..=MOST_TIMES).contains(&(times & 0x3F)) => {
                    Ok(Stage::Block(Block::Wait(times & 0x3F)))
                }
                _ => Err(Trouble::Unexpected),
            },
            _ => Err(Trouble::Unexpected),
        }
    }

    /// A card can be silent because it does not know a command. So once something was heard, it was not silent.
    fn count(&mut self, trouble: Trouble) -> Result<(), Trouble> {
        if self.tries == 0 {
            self.heard = None;
        }
        if trouble != Trouble::Silent {
            self.heard = Some(trouble);
        }
        self.tries += 1;
        if self.tries < TRIES { Ok(()) } else { Err(self.heard.unwrap_or(trouble)) }
    }

    fn told_block(&mut self, told: Told<'_>, sent: Block, talk: &mut dyn Talk) -> Stage {
        let result = match told {
            Told::Checked(block) => self.hear(block, sent, talk),
            _ => Err(trouble(told)),
        };
        let result = result.or_else(|trouble| {
            self.count(trouble)?;
            Ok(Stage::Block(match sent {
                Block::End => Block::End,
                _ if self.part.is_none() => Block::Received,
                _ => Block::NotReceived,
            }))
        });
        result.unwrap_or_else(|trouble| {
            if sent == Block::End {
                self.tries = 0;
                return Stage::Wake { turns_off: true };
            }
            talk.told(Err(trouble));
            Stage::Talk
        })
    }

    fn ask(&mut self, question: &mut Frame, talk: &mut dyn Talk) -> Ask {
        if let Stage::Talk = self.stage {
            self.message.clear();
            self.tries = 0;
            match talk.ask(&mut self.message) {
                Next::Send if self.message.is_cut() => return Ask::Fail(Trouble::TooLong),
                Next::Send => {
                    self.part = self.part_from(0);
                    self.stage = Stage::Block(Block::Information);
                }
                Next::Wake { turns_off: false } => self.stage = Stage::Block(Block::End),
                Next::Wake { turns_off } => self.stage = Stage::Wake { turns_off },
                Next::Wait(time) => return Ask::Wait(time),
                Next::Over => return Ask::Over,
                Next::Fail(trouble) => return Ask::Fail(trouble),
            }
        }
        let block = match self.stage {
            Stage::Introduce(_) => {
                question.extend(&[INTRODUCE, OURSELVES]);
                return Ask::Send(Question::new(INTRODUCTION));
            }
            Stage::Block(block) => block,
            Stage::Wake { turns_off } => return Ask::Wake { turns_off },
            Stage::Failed(trouble) => return Ask::Fail(trouble),
            Stage::Talk => return Ask::Over,
        };
        let mut within = self.wait;
        match block {
            Block::Information => {
                let (start, end) = self.part.unwrap_or_default();
                question.push(INFORMATION | self.number | if end < self.message.len() { MORE } else { 0 });
                question.extend(&self.message[start..end]);
            }
            Block::Received => question.push(RECEIVED | self.number),
            Block::NotReceived => question.push(RECEIVED | MORE | self.number),
            Block::Wait(times) => {
                question.extend(&[WAIT, times]);
                within = Cycles(self.wait.0.saturating_mul(u32::from(times)).min(LONGEST_WAIT + MARGIN.0));
            }
            Block::End => {
                question.push(END);
                within = INTRODUCTION;
            }
        }
        Ask::Send(Question { pause: core::mem::take(&mut self.pause), ..Question::new(within) })
    }

    fn told(&mut self, told: Told<'_>, talk: &mut dyn Talk) {
        self.stage = match self.stage {
            Stage::Introduce(card) => {
                let ats = if let Told::Checked(answer) = told { Ats::new(answer) } else { None };
                match ats {
                    Some(ats) => {
                        self.start(ats.longest(), ats.wait(), ats.pause());
                        self.ats = ats;
                        talk.chosen(Introduced::A(&card, &self.ats));
                        Stage::Talk
                    }
                    // It could have understood, so only without the field it surely listens to the same question again.
                    None => match self.count(trouble(told)) {
                        Ok(()) => Stage::Wake { turns_off: true },
                        Err(trouble) => Stage::Failed(trouble),
                    },
                }
            }
            Stage::Block(sent) => self.told_block(told, sent, talk),
            stage => stage,
        };
    }
}

impl<T: Talk> Dialog<a::Identity> for Asking<T> {
    fn chosen(&mut self, card: &a::Identity) {
        self.course.stage = if card.has_blocks() { Stage::Introduce(*card) } else { Stage::Failed(Trouble::OtherKind) };
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        self.course.ask(question, &mut self.talk)
    }

    fn told(&mut self, told: Told<'_>) {
        self.course.told(told, &mut self.talk);
    }
}

impl<T: Talk> Dialog<b::Identity> for Asking<T> {
    fn chosen(&mut self, card: &b::Identity) {
        if !card.has_blocks() {
            self.course.stage = Stage::Failed(Trouble::OtherKind);
            return;
        }
        self.course.start(longest(card.protocol[1] >> 4), wait(card.protocol[2] >> 4), Cycles(0));
        self.talk.chosen(Introduced::B(card));
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        self.course.ask(question, &mut self.talk)
    }

    fn told(&mut self, told: Told<'_>) {
        self.course.told(told, &mut self.talk);
    }
}

fn trouble(told: Told<'_>) -> Trouble {
    match told {
        Told::Checked(_) => Trouble::Unexpected,
        Told::Raw(_) | Told::Broken => Trouble::Damaged,
        Told::Silence => Trouble::Silent,
    }
}

/// What a block is, whoever sent it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Information { has_more: bool },
    Received { is_missing: bool },
    Wait,
    End,
}

/// The kind of a block, whether its number is 0, and what is in it. The number of a card and an address are skipped.
fn split(block: &[u8]) -> Option<(Kind, bool, &[u8])> {
    let (first, rest) = block.split_first()?;
    let has_more = first & MORE != 0;
    let (kind, skipped) = match first & !(MORE | HAS_NUMBER | 1) {
        INFORMATION => (Kind::Information { has_more }, 0),
        kind if kind == INFORMATION | HAS_ADDRESS => (Kind::Information { has_more }, 1),
        RECEIVED => (Kind::Received { is_missing: has_more }, 0),
        _ => match first & !HAS_NUMBER {
            END => (Kind::End, 0),
            WAIT => (Kind::Wait, 0),
            _ => return None,
        },
    };
    let skipped = skipped + usize::from(first & HAS_NUMBER != 0);
    Some((kind, first & 1 == 0, rest.get(skipped..)?))
}

/// The start of a block, with the number of the card when the reader used it.
fn start(out: &mut Frame, first: u8, card: Option<u8>) {
    match card {
        Some(card) => out.extend(&[first | HAS_NUMBER, card]),
        None => out.push(first),
    }
}

/// What a card does with the commands of a reader.
pub trait Application {
    /// A reader starts from the beginning.
    fn chosen(&mut self);

    /// Takes a whole command and writes the answer into an empty message.
    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work;

    /// The reader agreed to wait after a [`Work::Later`].
    fn resume(&mut self, answer: &mut Message) -> Work;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Done,
    /// Ask the reader for this many times the usual wait, from 1 to 59.
    Later(u8),
    /// Say nothing at all.
    Silence,
}

/// The card's side: a [`Tag`] that puts commands together and cuts answers into blocks, for an application that sees none
/// of it. In type B, the ATS is an empty one.
#[derive(Debug)]
pub struct Answering<A> {
    course: AnsweringCourse,
    application: A,
}

/// All of it but the family, as in [`AskingCourse`].
#[derive(Debug)]
struct AnsweringCourse {
    ats: Ats,
    is_open: bool,
    /// While the reader can still ask for another bit rate, which it can only do first of all: the number that it calls the
    /// card by. It gives one before it knows if the card has any use for it.
    rates_for: Option<u8>,
    takes_numbers: bool,
    /// The number of this card. One that takes none is 0.
    card: u8,
    /// Whom the reader calls inside of the card. The answer has it too.
    address: Option<u8>,
    /// The longest frame that the reader takes.
    longest: usize,
    /// Of the last block.
    number: u8,
    sent: Sent,
    command: Message,
    answer: Message,
}

/// The last block of the card, to be sent again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sent {
    Nothing,
    /// It has a part of the command, and wants the next one.
    Received,
    /// A part of the answer, from here to there.
    Information(usize, usize),
    Wait(u8),
}

impl<A: Application> Answering<A> {
    pub fn new(ats: Ats, application: A) -> Self {
        let course = AnsweringCourse {
            ats,
            is_open: false,
            rates_for: None,
            takes_numbers: false,
            card: 0,
            address: None,
            longest: 0,
            number: 1,
            sent: Sent::Nothing,
            command: Message::new(),
            answer: Message::new(),
        };
        Self { course, application }
    }

    pub fn application(&self) -> &A {
        &self.application
    }

    pub fn application_mut(&mut self) -> &mut A {
        &mut self.application
    }
}

impl AnsweringCourse {
    fn introduce(&mut self, reader: u8, out: &mut Frame) -> Reaction {
        self.is_open = true;
        let number = reader & 0x0F;
        self.rates_for = Some(number);
        self.takes_numbers = self.ats.takes_numbers();
        self.card = if self.takes_numbers { number } else { 0 };
        self.longest = longest(reader >> 4);
        out.push(self.ats.bytes.len() as u8 + 1);
        out.extend(&self.ats.bytes);
        Reaction::ANSWER
    }

    fn part_from(&self, start: usize) -> Sent {
        let has_address = start == 0 && self.address.is_some();
        let room = self.longest - AROUND - usize::from(self.card != 0) - usize::from(has_address);
        Sent::Information(start, self.answer.len().min(start + room))
    }

    fn work(&mut self, work: Work) -> bool {
        self.sent = match work {
            Work::Done => self.part_from(0),
            Work::Later(times) => Sent::Wait(times.clamp(1, MOST_TIMES)),
            Work::Silence => return false,
        };
        !self.answer.is_cut()
    }

    /// Whether the block gets an answer, which is then in `sent`.
    fn hear(&mut self, kind: Kind, is_same: bool, bytes: &[u8], application: &mut dyn Application) -> bool {
        match (kind, self.sent) {
            (Kind::Information { has_more }, sent) => {
                if sent != Sent::Received {
                    self.command.clear();
                }
                self.command.extend(bytes);
                self.sent = Sent::Received;
                if has_more {
                    return true;
                }
                self.sent = Sent::Nothing;
                self.answer.clear();
                !self.command.is_cut() && {
                    let work = application.command(&self.command, &mut self.answer);
                    self.work(work)
                }
            }
            (Kind::Wait, Sent::Wait(_)) => {
                self.answer.clear();
                let work = application.resume(&mut self.answer);
                self.work(work)
            }
            (Kind::Received { .. }, sent) if is_same => sent != Sent::Nothing,
            (Kind::Received { is_missing: false }, Sent::Information(_, end)) if end < self.answer.len() => {
                self.number ^= 1;
                self.sent = self.part_from(end);
                true
            }
            _ => false,
        }
    }

    fn block(&mut self, block: &[u8], out: &mut Frame, application: &mut dyn Application) -> Reaction {
        let Some((kind, is_even, bytes)) = split(block) else { return Reaction::Silence };
        let has_number = block[0] & HAS_NUMBER != 0;
        let is_for_me = if has_number { self.takes_numbers && block[1] & 0x0F == self.card } else { self.card == 0 };
        let has_address = matches!(kind, Kind::Information { .. }) && block[0] & HAS_ADDRESS != 0;
        if !is_for_me || has_address && !self.ats.takes_addresses() {
            return Reaction::Silence;
        }
        let card = has_number.then_some(self.card);
        let number = u8::from(!is_even);
        let is_same = number == self.number;
        if let Kind::Information { .. } = kind {
            self.number = number;
            // Only the first block of a command has it.
            if self.sent != Sent::Received {
                self.address = has_address.then(|| block[1 + usize::from(has_number)]);
            }
        }
        if kind == Kind::End {
            start(out, END, card);
            self.is_open = false;
            return Reaction::Send { has_checksum: true, is_last: true };
        }
        // Whoever only wants to know if the card is still there says that a block is missing that never came.
        let is_question = matches!(kind, Kind::Received { .. }) && !is_same;
        let is_heard = self.hear(kind, is_same, bytes, application);
        match self.sent {
            _ if !is_heard && is_question => start(out, RECEIVED | self.number, card),
            _ if !is_heard => return Reaction::Silence,
            Sent::Nothing => return Reaction::Silence,
            Sent::Received => start(out, RECEIVED | self.number, card),
            Sent::Information(from, to) => {
                let address = self.address.filter(|_| from == 0);
                let has_address = if address.is_some() { HAS_ADDRESS } else { 0 };
                let has_more = if to < self.answer.len() { MORE } else { 0 };
                start(out, INFORMATION | self.number | has_address | has_more, card);
                address.into_iter().for_each(|address| out.push(address));
                out.extend(&self.answer[from..to]);
            }
            Sent::Wait(times) => {
                start(out, WAIT, card);
                out.push(times);
            }
        }
        Reaction::ANSWER
    }

    fn chosen(&mut self, reader: Chosen) {
        self.is_open = false;
        self.rates_for = None;
        self.number = 1;
        self.sent = Sent::Nothing;
        if let Chosen::B { longest, number } = reader {
            (self.is_open, self.takes_numbers, self.card, self.longest) = (true, true, number, longest);
        }
    }

    fn told(&mut self, told: Told<'_>, answer: &mut Frame, application: &mut dyn Application) -> Reaction {
        let Told::Checked(block) = told else { return Reaction::Silence };
        // An offer to another card, after which ours can still come, or one that comes too late. Any block ends the time for
        // offers, also one for another card. Momentum has it like this too.
        if matches!(block, [first, ..] if first & 0xF0 == RATES && self.rates_for != Some(first & 0x0F)) {
            return Reaction::Silence;
        }
        self.rates_for = None;
        match *block {
            [INTRODUCE, reader] if !self.is_open => self.introduce(reader, answer),
            _ if !self.is_open => Reaction::Silence,
            [first, ref rates @ ..] if first & 0xF0 == RATES => {
                // Agreeing to a faster rate and then not taking it ends the conversation. A reader that hears nothing
                // stays with the one there is.
                let is_faster = matches!(rates, [has_rates, rate, ..] if has_rates & 0x10 != 0 && rate & 0x0F != 0);
                if is_faster {
                    return Reaction::Silence;
                }
                answer.push(first);
                Reaction::ANSWER
            }
            _ => self.block(block, answer, application),
        }
    }
}

impl<A: Application> Tag for Answering<A> {
    fn chosen(&mut self, reader: Chosen) {
        self.course.chosen(reader);
        self.application.chosen();
    }

    fn hears(&self) -> Hears {
        if self.course.is_open { Hears::Blocks } else { Hears::Commands }
    }

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        self.course.told(told, answer, &mut self.application)
    }
}

/// A card of type A of which nothing is known but how it talks.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct CardA {
    pub identity: a::Identity,
    pub ats: Ats,
}

/// A card of type B of which nothing is known but that it takes messages.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct CardB(pub b::Identity);

impl Stored for CardA {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Iso14443_4a
    }

    fn uid(&self) -> &[u8] {
        self.identity.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.identity.lines().chain(self.ats.lines())
    }
}

impl Stored for CardB {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Iso14443_4b
    }

    fn uid(&self) -> &[u8] {
        &self.0.uid
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.0.lines()
    }
}

/// Reads the part of a file that every card of type A that takes messages has. For type B, it is the one of
/// [`b::Loading`].
#[derive(Default, Debug)]
pub struct Loading {
    identity: a::Loading,
    t0: Option<u8>,
    optional: [Option<u8>; 3],
    historical: Option<Bytes<{ Ats::LONGEST }>>,
    ats: Option<Ats>,
}

const OPTIONAL: [&str; 3] = ["TA(1)", "TB(1)", "TC(1)"];

impl Loading {
    /// What the file says, when it is all there. The ATS is only known once the file was [over](Load::finish).
    pub fn card(&self) -> Option<CardA> {
        Some(CardA { identity: self.identity.identity()?, ats: self.ats.clone()? })
    }
}

impl Load for Loading {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self = Self::default();
        self.identity.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.identity.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let place = match field.key {
            "T0" => &mut self.t0,
            HISTORICAL if self.historical.is_none() => {
                let historical: Bytes<_> = bytes(field.value)?;
                // A card without them has no such line, so the rest of this one was cut off.
                if historical.is_empty() {
                    return Err(field.value.error(Fault::TooFew));
                }
                self.historical = Some(historical);
                return Ok(true);
            }
            key => match OPTIONAL.iter().position(|optional| *optional == key) {
                Some(at) => &mut self.optional[at],
                None => return Ok(false),
            },
        };
        if place.is_none() {
            *place = Some(field.value.bytes().one()?);
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.identity.finish()?;
        let mut ats = Ats::default();
        if let Some(t0) = self.t0 {
            ats.bytes.push(t0);
            for (at, byte) in self.optional.iter().enumerate().filter(|(at, _)| t0 >> (4 + at) & 1 != 0) {
                ats.bytes.push(byte.ok_or(Fault::Missing(OPTIONAL[at]))?);
            }
            ats.bytes.extend(self.historical.as_deref().unwrap_or_default());
            if ats.bytes.is_cut() {
                return Err(Fault::TooMany);
            }
        } else if self.historical.is_some() || self.optional.iter().any(Option::is_some) {
            return Err(Fault::Missing("T0"));
        }
        self.ats = Some(ats);
        Ok(())
    }
}
