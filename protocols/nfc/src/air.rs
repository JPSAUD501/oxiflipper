// SPDX-License-Identifier: GPL-3.0-only

//! The air between a reader and cards that are only programs, for the tests of every family. It can lose and damage what
//! goes through it.

use crate::{Card, Cycles, Frame, Heard, Reader, Receive, Reply, Step, Technology};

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
            Step::Over => return true,
        };
        let mut heard = Air::default();
        if let Some(question) = carry(send.frame, harm(send.frame)) {
            for (technology, card) in cards.iter_mut() {
                if *technology == send.technology
                    && let Reply::Send { frame, after, .. } = card.heard(&question)
                    && after <= send.listen.within
                {
                    heard.add(frame, harm(frame), after);
                }
            }
        }
        let receive = send.listen.receive;
        reader.heard(heard.get(receive));
    }
    matches!(reader.next(), Step::Over)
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
