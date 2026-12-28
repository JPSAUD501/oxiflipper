// SPDX-License-Identifier: GPL-3.0-only

//! What is said to a card as it is typed or named: a few commands of which all are known, or one question after the other
//! while the card keeps its field.

use core::cell::RefCell;
use core::convert::Infallible;

use oxiflipper_nfc::blocks::{Asking, Introduced, Message, Next, Talk};
use oxiflipper_nfc::{
    Ask, Checksum, Choosing, Cycles, Dialog, Frame, Question as Sent, Receive, Session, Told, Trouble as Loss, a, b,
};
use oxiflipper_ports::Near;

use super::{Air, Trouble};
use crate::{card::Uid, work::How};

/// How often it looks for the next question while the card waits.
const SOON: Cycles = Cycles::millis(5);
/// How long a frame waits for its answer when nobody says it, in milliseconds. No card needs longer to read or write.
pub(crate) const WITHIN: u16 = 50;

/// Who a card says it is, when it is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen {
    A(a::Identity),
    B(b::Identity),
    V([u8; 8]),
    F(oxiflipper_felica::Identity),
}

impl Chosen {
    pub fn uid(&self) -> Uid {
        match self {
            Self::A(card) => Uid::new(card.uid.bytes()),
            Self::B(card) => Uid::new(&card.uid),
            Self::V(uid) => Uid::new(uid),
            Self::F(card) => Uid::new(&card.idm),
        }
    }
}

impl From<a::Identity> for Chosen {
    fn from(card: a::Identity) -> Self {
        Self::A(card)
    }
}

impl From<b::Identity> for Chosen {
    fn from(card: b::Identity) -> Self {
        Self::B(card)
    }
}

impl From<oxiflipper_iso15693::Identity> for Chosen {
    fn from(card: oxiflipper_iso15693::Identity) -> Self {
        Self::V(card.uid)
    }
}

impl From<oxiflipper_felica::Identity> for Chosen {
    fn from(card: oxiflipper_felica::Identity) -> Self {
        Self::F(card)
    }
}

/// Where the commands come from, and where the answers go.
pub(super) trait Script {
    /// The card is ready, for the first time or once more.
    fn chosen(&mut self, _: Chosen) {}

    /// Puts the next command where it goes out.
    fn ask(&mut self, command: &mut dyn FnMut(&[u8])) -> Turn;

    /// What came back, and whether it had the right checksum, which is not here.
    fn hear(&mut self, answer: Result<(&[u8], bool), Loss>);
}

/// What a [`Script`] does next.
pub(super) enum Turn {
    Say {
        /// Only for a frame. A card that takes whole commands says that itself, and has a checksum always.
        within: Cycles,
        has_checksum: bool,
    },
    Wait,
    ChooseAgain,
    Over,
    Fail(Loss),
}

/// Each command is a frame.
pub(super) struct Frames<S>(pub S);

impl<I: Clone + Into<Chosen>, S: Script> Dialog<I> for Frames<S> {
    fn chosen(&mut self, card: &I) {
        self.0.chosen(card.clone().into());
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        match self.0.ask(&mut |bytes| question.extend(bytes)) {
            Turn::Say { within, has_checksum: true } => Ask::Send(Sent::new(within)),
            Turn::Say { within, .. } => Ask::Send(Sent::raw(within, Receive::Checked)),
            Turn::Wait => Ask::Wait(SOON),
            Turn::ChooseAgain => Ask::Wake { turns_off: false },
            Turn::Over => Ask::Over,
            Turn::Fail(loss) => Ask::Fail(loss),
        }
    }

    fn told(&mut self, told: Told<'_>) {
        self.0.hear(match told {
            Told::Checked(bytes) => Ok((bytes, true)),
            Told::Raw(frame) => Ok((frame.bytes(), false)),
            Told::Broken => Err(Loss::Damaged),
            Told::Silence => Err(Loss::Silent),
        });
    }
}

/// Each command goes in as many blocks as it needs.
pub(super) struct Messages<S>(pub S);

impl<S: Script> Talk for Messages<S> {
    fn chosen(&mut self, card: Introduced<'_>) {
        self.0.chosen(match card {
            Introduced::A(card, _) => Chosen::A(*card),
            Introduced::B(card) => Chosen::B(*card),
        });
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        match self.0.ask(&mut |bytes| command.extend(bytes)) {
            Turn::Say { .. } => Next::Send,
            Turn::Wait => Next::Wait(SOON),
            Turn::ChooseAgain => Next::Wake { turns_off: false },
            Turn::Over => Next::Over,
            Turn::Fail(loss) => Next::Fail(loss),
        }
    }

    fn told(&mut self, answer: Result<&[u8], Loss>) {
        self.0.hear(answer.map(|bytes| (bytes, true)));
    }
}

/// Who it was, when somebody was there, and how it ended.
pub(super) type Talked = (Option<Chosen>, Result<(), Loss>);

impl<N: Near> Air<'_, N> {
    async fn ask_all<C, D>(&mut self, mut reader: Session<C, D>) -> Result<Talked, Trouble>
    where
        C: Choosing<Identity: Into<Chosen>>,
        D: Dialog<C::Identity>,
    {
        self.talk(&mut reader).await?;
        Ok((reader.identity().cloned().map(Into::into), reader.result().unwrap_or(Err(Loss::Gone))))
    }

    /// Says all of it to a card that talks this way. `chooses` is for a frame: without it nobody hears the first one who
    /// did not get chosen by hand.
    pub(super) async fn say_all(&mut self, how: How, chooses: bool, script: impl Script) -> Result<Talked, Trouble> {
        fn session<C: Choosing, D: Dialog<C::Identity>>(chooses: bool, dialog: D) -> Session<C, D> {
            if chooses { Session::new(dialog) } else { Session::without_choosing(dialog) }
        }
        match how {
            How::BlocksA => self.ask_all::<a::Choosing, _>(Session::new(Asking::new(Messages(script)))).await,
            How::BlocksB => self.ask_all::<b::Choosing, _>(Session::new(Asking::new(Messages(script)))).await,
            How::FramesA => self.ask_all::<a::Choosing, _>(session(chooses, Frames(script))).await,
            How::FramesB => self.ask_all::<b::Choosing, _>(session(chooses, Frames(script))).await,
            How::FramesV => self.ask_all::<oxiflipper_iso15693::Choosing, _>(session(chooses, Frames(script))).await,
            How::FramesF => self.ask_all::<oxiflipper_felica::Choosing, _>(session(chooses, Frames(script))).await,
        }
    }
}

/// Between somebody who asks one thing at a time and the job that has the card. There is one question, and one answer.
#[derive(Default)]
pub struct Line {
    question: RefCell<Option<Question>>,
    answer: RefCell<Option<(How, Answer)>>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    pub how: How,
    pub choose: Choose,
    /// Whether the checksum goes after a frame.
    pub adds_check: bool,
    /// How long a frame waits for its answer, in waves of the field. None is as long as any card needs.
    pub within: Option<u32>,
    /// None only looks if there is such a card.
    pub bytes: Option<Message>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choose {
    /// Who asks does that alone, frame by frame. Whole commands have no such way.
    Never,
    /// When it was not chosen yet.
    Once,
    /// Also when it was.
    Again,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Answer {
    /// The card, when it was chosen for this.
    pub card: Option<Chosen>,
    /// The checksum that went out after the bytes.
    pub check: Option<[u8; 2]>,
    /// With the checksum when it is a frame.
    pub bytes: Message,
    /// Whether it has the one that belongs there. Many answers of type A have none.
    pub is_checked: bool,
    pub result: Result<(), Loss>,
}

impl Line {
    pub const fn new() -> Self {
        Self { question: RefCell::new(None), answer: RefCell::new(None) }
    }

    /// The one before has to have its answer. If not, nobody gets that any more.
    pub fn ask(&self, question: Question) {
        self.clear();
        self.question.replace(Some(question));
    }

    /// With how it was asked.
    pub fn take_answer(&self) -> Option<(How, Answer)> {
        self.answer.take()
    }

    pub fn clear(&self) {
        self.question.take();
        self.answer.take();
    }

    /// How the question that waits is said, and whether a card is chosen for it.
    fn wants(&self) -> Option<(How, Choose)> {
        self.question.borrow().as_ref().map(|question| (question.how, question.choose))
    }

    fn answer(&self, card: Option<Chosen>, heard: Result<(&[u8], bool), Loss>) {
        let Some(Question { how, choose, adds_check, bytes, .. }) = self.question.take() else { return };
        let checksum = how.checksum();
        let check = bytes.filter(|_| adds_check).zip(checksum).map(|(bytes, checksum)| checksum.of(&bytes));
        let mut answer = Message::new();
        let (mut is_checked, mut result) = (true, heard.map(|_| ()));
        if let Ok((bytes, is_right)) = heard {
            answer.extend(bytes);
            is_checked = is_right;
            if let Some(checksum) = checksum.filter(|_| is_right && !bytes.is_empty()) {
                answer.extend(&checksum.of(bytes));
            }
            if answer.is_cut() {
                result = Err(Loss::TooLong);
            }
        }
        let card = card.filter(|_| choose == Choose::Again);
        self.answer.replace(Some((how, Answer { card, check, bytes: answer, is_checked, result })));
    }
}

impl How {
    /// None is for whole commands, whose blocks have their own.
    pub(crate) const fn checksum(self) -> Option<Checksum> {
        match self {
            Self::BlocksA | Self::BlocksB => None,
            Self::FramesA => Some(Checksum::A),
            Self::FramesB | Self::FramesV => Some(Checksum::B),
            Self::FramesF => Some(Checksum::F),
        }
    }
}

/// A card that answers one question after the other, for as long as they are said in the same way.
struct Live<'a> {
    line: &'a Line,
    how: How,
    card: Option<Chosen>,
    /// It was chosen, and nothing was said to it since.
    is_new: bool,
    is_lost: bool,
}

impl Script for Live<'_> {
    fn chosen(&mut self, card: Chosen) {
        (self.card, self.is_new) = (Some(card), true);
    }

    fn ask(&mut self, command: &mut dyn FnMut(&[u8])) -> Turn {
        let Some((how, choose)) = self.line.wants() else { return if self.is_lost { Turn::Over } else { Turn::Wait } };
        match (choose, self.card) {
            // It starts over, with the question that waits.
            _ if self.is_lost || how != self.how => return Turn::Over,
            (Choose::Once | Choose::Again, None) => return Turn::Over,
            (Choose::Again, Some(_)) if !self.is_new => return Turn::ChooseAgain,
            _ => {}
        }
        let question = self.line.question.borrow();
        let Some(Question { adds_check, within, bytes, .. }) = question.as_ref() else { return Turn::Wait };
        let Some(bytes) = bytes else {
            drop(question);
            self.line.answer(self.card, Ok((&[], true)));
            return Turn::Wait;
        };
        command(bytes);
        self.is_new = false;
        Turn::Say { within: within.map_or(Cycles::millis(WITHIN.into()), Cycles), has_checksum: *adds_check }
    }

    fn hear(&mut self, answer: Result<(&[u8], bool), Loss>) {
        // A card that takes whole commands lost its place in them.
        self.is_lost = answer.is_err() && self.how.checksum().is_none();
        self.line.answer(self.card, answer);
    }
}

/// Answers the questions until it is stopped. Between two of them the card keeps its field.
pub(super) async fn converse<N: Near>(air: &mut Air<'_, N>, line: &Line) -> Result<Infallible, Trouble> {
    loop {
        let Some((how, choose)) = line.wants() else {
            air.sleep(5).await?;
            continue;
        };
        let live = Live { line, how, card: None, is_new: false, is_lost: false };
        if let (card, Err(loss)) = air.say_all(how, choose != Choose::Never, live).await? {
            line.answer(card, Err(loss));
        }
    }
}
