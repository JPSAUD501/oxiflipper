// SPDX-License-Identifier: GPL-3.0-only

//! The air between a reader and cards that are only programs, for the tests of every family. It can lose and damage what
//! goes through it.

use crate::{Card, Checksum, Cycles, Frame, Heard, Reader, Receive, Reply, Step, Technology};

/// What happens to a frame on its way. Each one that a card sends has its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Harm {
    None,
    /// Nobody hears it.
    Lose,
    /// It is heard, and is no frame any more.
    Break,
    /// This bit arrives as the other one, and the parity does not show it. A bit after the end is the last one.
    Flip(usize),
}

/// Lets a reader talk until it is done, or has done this many steps. It says whether it was done.
///
/// All cards are in the field at once. `harm` is asked about every frame, whoever sent it.
pub fn meet(
    reader: &mut impl Reader,
    cards: &mut [(Technology, &mut dyn Card)],
    mut harm: impl FnMut(&Frame) -> Harm,
    steps: usize,
) -> bool {
    for _ in 0..steps {
        let send = match reader.next() {
            Step::Send(send) => send,
            Step::Reset(_) => {
                cards.iter_mut().for_each(|(_, card)| card.field_lost());
                continue;
            }
            Step::Wait(_) => continue,
            Step::Over => return true,
        };
        let mut heard = Air::default();
        if let Some(question) = carry(send.frame, harm(send.frame)) {
            for (technology, card) in cards.iter_mut() {
                if *technology != send.technology {
                    continue;
                }
                if let Reply::Send { frame, after, .. } = card.heard(&question)
                    && after <= send.listen.within
                {
                    heard.add(frame, harm(frame), after);
                }
                card.answered(&question);
            }
        }
        let receive = send.listen.receive;
        reader.heard(heard.get(receive));
    }
    false
}

/// The frame that arrives, if one does.
fn carry(frame: &Frame, harm: Harm) -> Option<Frame> {
    match harm {
        Harm::None => Some(frame.clone()),
        Harm::Lose | Harm::Break => None,
        Harm::Flip(flipped) => {
            let flipped = flipped.min(frame.bits().saturating_sub(1));
            let mut harmed = Frame::new();
            for at in 0..frame.bits() {
                harmed.push_bit(frame.bit(at) != Some(at == flipped));
            }
            Some(harmed)
        }
    }
}

/// What the cards put on the field after one question.
#[derive(Default)]
struct Air {
    frame: Option<(Frame, Cycles)>,
    /// The first bit at which two cards differ.
    collision: Option<usize>,
    is_broken: bool,
}

impl Air {
    fn add(&mut self, frame: &Frame, harm: Harm, after: Cycles) {
        self.is_broken |= harm == Harm::Break;
        let Some(frame) = carry(frame, harm) else { return };
        let Some((before, start)) = &self.frame else {
            self.frame = Some((frame, after));
            return;
        };
        // Bits only lie on top of each other when both cards start at the same moment.
        self.is_broken |= *start != after;
        let end = before.bits().max(frame.bits());
        let differs = (0..end).find(|at| before.bit(*at) != frame.bit(*at));
        self.collision = [self.collision, differs].into_iter().flatten().min();
        let mut both = Frame::new();
        (0..end).for_each(|at| both.push_bit(before.bit(at) == Some(true) || frame.bit(at) == Some(true)));
        self.frame = Some((both, after));
    }

    fn get(&self, receive: Receive) -> Heard<'_> {
        match (&self.frame, self.collision) {
            _ if self.is_broken => Heard::Broken,
            (None, _) => Heard::Silence,
            (Some((frame, _)), Some(at)) if receive == Receive::Collisions => Heard::Collision { frame, at },
            (Some(_), Some(_)) => Heard::Broken,
            (Some((frame, _)), None) if frame.has_own_parity() && receive != Receive::Kept => Heard::Broken,
            (Some((frame, _)), None) => Heard::Frame(frame),
        }
    }
}

/// When a card of type B says who it is while cards take turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turns {
    /// In the turn that chance gave it, as [`b::Chip`](crate::b::Chip) does.
    Any,
    /// Only when chance gave it the first one. It does not know the question for the others.
    First,
    /// Never. It only answers when all are asked at once.
    None,
}

/// A card of type B with less obliging habits than those of [`b::Chip`](crate::b::Chip). ISO/IEC 14443-3 allows all of
/// them, in 7.6.1, 7.8 and 7.9.
#[derive(Debug)]
pub struct Habits<C> {
    card: C,
    turns: Turns,
    /// Whether it says who it is in 13 bytes and not in 12.
    is_long: bool,
    answer: Frame,
}

impl<C: Card> Habits<C> {
    pub fn new(card: C, turns: Turns, is_long: bool) -> Self {
        Self { card, turns, is_long, answer: Frame::new() }
    }
}

impl<C: Card> Card for Habits<C> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let is_known = match *frame.bytes() {
            [turn, _, _] if turn & 0x0F == 0x05 => self.turns == Turns::Any,
            [0x05, _, options, _, _] => self.turns != Turns::None || options & 0x07 == 0,
            _ => true,
        };
        if !is_known {
            return Reply::Silence;
        }
        match self.card.heard(frame) {
            Reply::Send { frame, after, is_last } if self.is_long && matches!(frame.bytes(), [0x50, ..]) => {
                self.answer.clear();
                self.answer.extend(frame.checked(Checksum::B).unwrap_or_default());
                self.answer.push(0x00);
                self.answer.push_checksum(Checksum::B);
                Reply::Send { frame: &self.answer, after, is_last }
            }
            reply => reply,
        }
    }

    fn answered(&mut self, question: &Frame) {
        self.card.answered(question);
    }

    fn chosen(&mut self) {
        self.card.chosen();
    }

    fn field_lost(&mut self) {
        self.card.field_lost();
    }
}
