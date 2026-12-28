// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Frame, Question, Told};

use crate::command::{DONE, DONE_AND_WORN, LITE_READ, READ, WRITE, answered, blocks, read, write};
use crate::identity::Work;
use crate::{Family, Identity, LiteBlock, Proof};

/// How often a question is asked before the card is given another chance.
pub(crate) const TRIES: u8 = 3;

/// What it takes to log in to a Lite.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Login {
    pub key: [u8; 16],
    /// Any number that is not the same every time.
    pub challenge: [u8; 16],
}

/// How far a card and a reader trust each other.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Trust {
    /// Nobody asked, or the card did not get that far.
    #[default]
    None,
    /// The card has another key.
    WrongKey,
    /// The card proved that it has this key.
    Genuine,
    /// It also believes the reader, and gives what is only for whoever has the key.
    LoggedIn,
}

/// Logs in to a Lite, before a dialog does what it is for.
#[derive(Debug)]
pub(crate) struct Entering {
    login: Option<Login>,
    stage: Stage,
    trust: Trust,
    proof: Option<Proof>,
    was_refused: bool,
    /// The answer to a proof was lost, so that the card may refuse it only because it knows it.
    is_unsure: bool,
    /// The card did not refuse the login, and it came to nothing all the same.
    was_lost: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Challenge,
    Prove,
    /// How often the card was written, which the next proof has to say.
    Count,
    Enter([u8; 3]),
    /// Whether the card took it.
    Check,
    Over,
}

/// The older chip, which has no way to believe a reader.
fn is_old(card: &Identity) -> bool {
    card.ic().is_some_and(|ic| ic.family == Family::Lite)
}

impl Entering {
    pub fn new(login: Option<Login>) -> Self {
        Self {
            login,
            stage: Stage::Over,
            trust: Trust::None,
            proof: None,
            was_refused: false,
            is_unsure: false,
            was_lost: false,
        }
    }

    /// The card lost what it knew.
    pub fn start(&mut self) {
        self.proof = None;
        (self.was_refused, self.is_unsure, self.was_lost) = (false, false, false);
        self.stage = if self.login.is_some() { Stage::Challenge } else { Stage::Over };
    }

    pub fn is_over(&self) -> bool {
        self.stage == Stage::Over
    }

    pub fn trust(&self) -> Trust {
        self.trust
    }

    /// The key, when the card proved that it is the right one.
    pub fn proven_key(&self) -> Option<[u8; 16]> {
        let is_right = matches!(self.trust, Trust::Genuine | Trust::LoggedIn);
        self.login.filter(|_| is_right).map(|login| login.key)
    }

    /// What to prove a write with, when the card believes the reader.
    pub fn proof(&self) -> Option<&Proof> {
        self.proof.as_ref().filter(|_| self.trust == Trust::LoggedIn)
    }

    /// Goes on without being logged in.
    pub fn give_up(&mut self) {
        self.was_lost = true;
        self.stage = Stage::Over;
    }

    /// Whether what the card refuses now is only refused because the login was lost.
    pub fn was_lost(&self) -> bool {
        self.was_lost
    }

    /// Writes the next question.
    pub fn ask(&mut self, card: &Identity, question: &mut Frame) -> Question {
        let idm = card.idm;
        let proof = if is_old(card) { LiteBlock::Mac } else { LiteBlock::MacA };
        match self.stage {
            Stage::Challenge | Stage::Over => {
                let challenge = self.login.map_or([0; 16], |login| login.challenge);
                write(question, idm, [(LiteBlock::Rc.number(), challenge)]);
                return Question::new(card.wait(Work::Write, 1));
            }
            Stage::Enter(count) => {
                write(question, idm, proven(self.proof.as_ref(), count, LiteBlock::State, &ENTERED));
                return Question::new(card.wait(Work::Write, 2));
            }
            Stage::Prove => read(question, idm, LITE_READ, &[LiteBlock::Id.number(), proof.number()]),
            Stage::Count => read(question, idm, LITE_READ, &[LiteBlock::Wcnt.number()]),
            Stage::Check => read(question, idm, LITE_READ, &[LiteBlock::State.number()]),
        }
        Question::new(card.wait(Work::Read, 2))
    }

    /// Whether this was an answer.
    pub fn told(&mut self, card: &Identity, told: Told<'_>) -> bool {
        let command = if matches!(self.stage, Stage::Challenge | Stage::Enter(_)) { WRITE } else { READ };
        let Some(rest) = answered(told, command, card.idm) else {
            self.is_unsure |= matches!(self.stage, Stage::Enter(_));
            return false;
        };
        if command == WRITE {
            let &[first, second] = rest else { return false };
            let is_done = is_done([first, second]);
            self.stage = match self.stage {
                Stage::Challenge if is_done => {
                    self.proof = self.login.map(|login| Proof::new(&login.key, &login.challenge));
                    Stage::Prove
                }
                Stage::Enter(_) if is_done => Stage::Check,
                // When its answer was lost, the card counted the write, and refuses the same proof a second time.
                Stage::Enter(_) if !self.was_refused => {
                    (self.was_refused, self.is_unsure) = (true, false);
                    Stage::Count
                }
                _ => {
                    self.was_lost = self.is_unsure;
                    Stage::Over
                }
            };
            return true;
        }
        let Some(answer) = blocks(rest) else { return false };
        self.stage = match (self.stage, answer, &self.proof) {
            (Stage::Prove, Ok([id, theirs]), Some(proof)) => {
                let ours = match is_old(card) {
                    true => proof.of_old_read(id),
                    false => proof.of_read(&[LiteBlock::Id.number(), LiteBlock::MacA.number()], id),
                };
                let is_right = theirs[..8] == ours;
                self.trust = if is_right { Trust::Genuine } else { Trust::WrongKey };
                if is_right && !is_old(card) { Stage::Count } else { Stage::Over }
            }
            (Stage::Count, Ok([[a, b, c, ..]]), _) => Stage::Enter([*a, *b, *c]),
            (Stage::Check, Ok([state]), _) => {
                if state[0] == ENTERED[0] {
                    self.trust = Trust::LoggedIn;
                }
                Stage::Over
            }
            (_, Err(_), _) => Stage::Over,
            // It says too much or too little.
            _ => return false,
        };
        true
    }
}

/// What the state is once a reader is logged in.
const ENTERED: [u8; 16] = {
    let mut state = [0; 16];
    state[0] = 1;
    state
};

pub(crate) fn is_done(status: [u8; 2]) -> bool {
    status == DONE || status == DONE_AND_WORN
}

/// A block and the proof for it, as they are written together.
pub(crate) fn proven(proof: Option<&Proof>, count: [u8; 3], block: LiteBlock, data: &[u8; 16]) -> [(u8, [u8; 16]); 2] {
    let mut second = [0; 16];
    if let Some(proof) = proof {
        second[..8].copy_from_slice(&proof.of_write(count, block, data));
    }
    second[8..11].copy_from_slice(&count);
    [(block.number(), *data), (LiteBlock::MacA.number(), second)]
}
