// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Dialog, Frame, Question, Told, Trouble};

use crate::command::{LITE_READ, READ, WRITE, answered, blocks, read, write};
use crate::identity::Work;
use crate::login::{Entering, TRIES, is_done, proven};
use crate::{Card, Identity, Kind, LiteBlock, Login, Trust};

/// How much of the data of one card is on another one.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Outcome {
    pub written: u8,
    /// They had the right data already.
    pub same: u8,
    pub failed: u8,
    /// The first one that failed.
    pub first: Option<LiteBlock>,
}

/// Puts the data of a Lite on another one: the 14 blocks that are for it, and nothing that says who a card is or what may
/// be done with it. Those cannot be taken back.
///
/// Each block is read before, and only written when it has something else in it, because a card counts its writes and
/// wears out. Then it is read once more. With a [`Login`], everything that is written also has a proof.
#[derive(Debug)]
pub struct Writing<'a> {
    from: &'a Card,
    /// Who it is written on.
    card: Identity,
    entering: Entering,
    stage: Stage,
    tries: u8,
    has_woken: bool,
    outcome: Outcome,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Now {
    block: LiteBlock,
    at: usize,
    data: [u8; 16],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Start,
    Compare(Now),
    /// The proof needs to know how often the card was written.
    Count(Now),
    Write(Now, Option<[u8; 3]>),
    Verify(Now),
    /// The card refused it after an answer that was lost. When it did it the first time, the count in the proof was old.
    Doubt(Now),
    Over,
    Fail(Trouble),
}

impl<'a> Writing<'a> {
    pub fn new(from: &'a Card, login: Option<Login>) -> Self {
        Self {
            from,
            card: Identity::default(),
            entering: Entering::new(login),
            stage: Stage::Start,
            tries: 0,
            has_woken: false,
            outcome: Outcome::default(),
        }
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    pub fn trust(&self) -> Trust {
        self.entering.trust()
    }

    /// Goes on with the first block from this one on that there is data for.
    fn block(&self, from: usize) -> Stage {
        LiteBlock::all()
            .enumerate()
            .skip(from)
            .filter(|(_, block)| matches!(block, LiteBlock::Pad(_)))
            .find_map(|(at, block)| {
                let source = self.from.block(block).filter(|block| block.is_read())?;
                Some(Stage::Compare(Now { block, at, data: *source.data }))
            })
            .unwrap_or(Stage::Over)
    }

    fn write(&self, now: Now) -> Stage {
        if self.entering.proof().is_some() { Stage::Count(now) } else { Stage::Write(now, None) }
    }

    fn done(&mut self, now: Now, is_right: bool) -> Stage {
        if is_right {
            self.outcome.written += 1;
        } else {
            self.outcome.failed += 1;
            self.outcome.first = self.outcome.first.or(Some(now.block));
        }
        self.after(now)
    }

    /// To wake the card undoes what was done for this block, so it only gets another chance for the next one.
    fn after(&mut self, now: Now) -> Stage {
        self.has_woken = false;
        self.block(now.at + 1)
    }

    /// Whether this is an answer to the question, and goes on if it is.
    fn take(&mut self, rest: &[u8]) -> bool {
        self.stage = match (self.stage, blocks(rest)) {
            (Stage::Write(now, _), _) => match *rest {
                [first, second] if is_done([first, second]) => Stage::Verify(now),
                [_, _] if self.tries > 0 => Stage::Doubt(now),
                [_, _] => self.done(now, false),
                _ => return false,
            },
            (Stage::Compare(now), Some(Ok([theirs]))) if *theirs == now.data => {
                self.outcome.same += 1;
                self.after(now)
            }
            // It can still take what it does not show.
            (Stage::Compare(now), Some(Ok([_]) | Err(_))) => self.write(now),
            (Stage::Count(now), Some(Ok([[a, b, c, ..]]))) => Stage::Write(now, Some([*a, *b, *c])),
            (Stage::Count(now) | Stage::Doubt(now), Some(Err(_))) => self.done(now, false),
            (Stage::Verify(now) | Stage::Doubt(now), Some(Ok([theirs]))) => self.done(now, *theirs == now.data),
            // The card said that it did it, and does not show it.
            (Stage::Verify(now), Some(Err(_))) => self.done(now, true),
            _ => return false,
        };
        true
    }
}

impl Dialog<Identity> for Writing<'_> {
    fn chosen(&mut self, card: &Identity) {
        self.stage = match self.stage {
            _ if card.kind() != Kind::Lite || self.from.kind() != Kind::Lite => Stage::Fail(Trouble::OtherKind),
            Stage::Start => self.block(0),
            // Nobody knows whether it did that before it forgot who is there.
            Stage::Count(now) | Stage::Write(now, _) | Stage::Verify(now) | Stage::Doubt(now) => Stage::Compare(now),
            stage => stage,
        };
        self.card = *card;
        self.entering.start();
        self.tries = 0;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.tries == TRIES {
            if !self.has_woken {
                self.has_woken = true;
                return Ask::Wake { turns_off: true };
            }
            if self.entering.is_over() {
                return Ask::Fail(Trouble::Silent);
            }
            self.entering.give_up();
            self.tries = 0;
        }
        let card = self.card;
        match self.stage {
            Stage::Start | Stage::Over => return Ask::Over,
            Stage::Fail(trouble) => return Ask::Fail(trouble),
            _ if !self.entering.is_over() => return Ask::Send(self.entering.ask(&card, question)),
            Stage::Write(now, count) => {
                match count {
                    Some(count) => {
                        write(question, card.idm, proven(self.entering.proof(), count, now.block, &now.data));
                    }
                    None => write(question, card.idm, [(now.block.number(), now.data)]),
                }
                return Ask::Send(Question::new(card.wait(Work::Write, 2)));
            }
            Stage::Compare(now) | Stage::Verify(now) | Stage::Doubt(now) => {
                read(question, card.idm, LITE_READ, &[now.block.number()]);
            }
            Stage::Count(_) => read(question, card.idm, LITE_READ, &[LiteBlock::Wcnt.number()]),
        }
        Ask::Send(Question::new(card.wait(Work::Read, 1)))
    }

    fn told(&mut self, told: Told<'_>) {
        let is_taken = if self.entering.is_over() {
            let command = if let Stage::Write(..) = self.stage { WRITE } else { READ };
            answered(told, command, self.card.idm).is_some_and(|rest| self.take(rest))
        } else {
            self.entering.told(&self.card, told)
        };
        if is_taken {
            self.tries = 0;
        } else {
            self.tries += 1;
        }
    }
}
