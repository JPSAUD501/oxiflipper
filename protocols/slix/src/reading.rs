// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_iso15693::{ANSWER, Card, answered, ask};
use oxiflipper_nfc::{Ask, Cycles, Dialog, Frame, Question, Told, Trouble};

use crate::command::{AFI_LOCKED, CONDITION_LOCKED, DSFID_LOCKED, EAS_ALARM, EAS_LOCKED, INFO, SIGNATURE};
use crate::{Condition, Model, NXP, Opened, Password, Slix};

const TRIES: u8 = 3;
/// Momentum gives the tag twice as long for its signature.
const SIGNATURE_ANSWER: Cycles = Cycles(2 * 4202).plus(Cycles(500));

/// Reads all that a tag gives: what every tag of ISO15693 has, and then what NXP adds.
///
/// The passwords are never told by a tag. Those that nobody knows stay what they are at first, and so do the facts that
/// it keeps to itself.
///
/// What a tag has no answer to is not in the card either, and nothing there says so. So the tag has to be there at the end,
/// and an answer that was damaged each time is no good end, as with [`oxiflipper_iso15693::Reading`].
#[derive(Debug)]
pub struct Reading<'a> {
    below: oxiflipper_iso15693::Reading<'a>,
    slix: &'a mut Slix,
    model: Option<Model>,
    stage: Stage,
    tries: u8,
    /// It said something after the last question that it did not answer.
    is_there: bool,
    /// It has an answer to what is asked now, and that was damaged.
    is_damaged: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Start,
    Below,
    Info,
    Signature,
    Alarm,
    Over,
}

impl<'a> Reading<'a> {
    pub fn new(card: &'a mut Card, slix: &'a mut Slix) -> Self {
        let below = oxiflipper_iso15693::Reading::new(card);
        Self { below, slix, model: None, stage: Stage::Start, tries: 0, is_there: false, is_damaged: false }
    }

    pub fn card(&self) -> &Card {
        self.below.card()
    }

    pub fn slix(&self) -> &Slix {
        self.slix
    }

    pub fn model(&self) -> Option<Model> {
        self.model
    }

    /// Whether the tag said which blocks are locked.
    pub fn knows_locks(&self) -> bool {
        self.below.knows_locks()
    }

    fn go_on(&mut self) {
        self.tries = 0;
        self.is_damaged = false;
        self.stage = match self.stage {
            Stage::Below if self.model == Some(Model::Slix2) => Stage::Info,
            Stage::Below | Stage::Signature => Stage::Alarm,
            Stage::Info => Stage::Signature,
            Stage::Start | Stage::Alarm | Stage::Over => Stage::Over,
        };
    }

    /// Whether the answer is one to the question.
    fn told_data(&mut self, data: &[u8]) -> bool {
        match (self.stage, data) {
            (Stage::Info, &[pointer, condition, locks, _, _, _, _]) => {
                self.slix.pointer = pointer;
                self.slix.condition = Condition(condition);
                self.slix.is_condition_locked = locks & CONDITION_LOCKED != 0;
                self.slix.is_eas_locked = locks & EAS_LOCKED != 0;
                let card = self.below.card_mut();
                card.is_afi_locked = locks & AFI_LOCKED != 0;
                card.is_dsfid_locked = locks & DSFID_LOCKED != 0;
                true
            }
            (Stage::Signature, data) => {
                self.slix.signature = data.try_into().ok();
                self.slix.signature.is_some()
            }
            (Stage::Alarm, data) => {
                self.slix.has_eas = data == crate::command::ALARM;
                self.slix.has_eas
            }
            _ => false,
        }
    }
}

impl<I: Opened> Dialog<I> for Reading<'_> {
    fn chosen(&mut self, card: &I) {
        self.tries = 0;
        self.is_there = true;
        if self.stage == Stage::Start {
            *self.slix = Slix::new();
            self.model = Model::of(card.uid());
            self.stage = Stage::Below;
        }
        if let Some(password) = card.password() {
            self.slix.set_password(Password::Privacy, password);
        }
        self.below.chosen(card);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.model.is_none() {
            return Ask::Fail(Trouble::OtherKind);
        }
        if self.stage == Stage::Below {
            match Dialog::<I>::ask(&mut self.below, question) {
                Ask::Over => self.go_on(),
                other => return other,
            }
        }
        if self.tries == TRIES {
            if self.is_damaged {
                return Ask::Fail(Trouble::Damaged);
            }
            self.go_on();
        }
        let uid = self.below.card().uid;
        let (command, within) = match self.stage {
            Stage::Info => (INFO, ANSWER),
            Stage::Signature => (SIGNATURE, SIGNATURE_ANSWER),
            Stage::Alarm => (EAS_ALARM, ANSWER),
            Stage::Over if !self.is_there => return Ask::Wake { turns_off: false },
            Stage::Start | Stage::Below | Stage::Over => return Ask::Over,
        };
        ask(question, uid, command, Some(NXP));
        Ask::Send(Question::new(within))
    }

    fn told(&mut self, told: Told<'_>) {
        if self.stage == Stage::Below {
            return Dialog::<I>::told(&mut self.below, told);
        }
        let answer = match told {
            Told::Checked(answer) => answered(answer),
            _ => None,
        };
        self.is_there = answer.is_some();
        self.is_damaged |= matches!(told, Told::Raw(_) | Told::Broken);
        match answer {
            Some(Ok(data)) if self.told_data(data) => self.go_on(),
            // It keeps that to itself. A tag whose bit is off says nothing to the gate.
            Some(Err(_)) => self.go_on(),
            _ if self.stage == Stage::Alarm && matches!(told, Told::Silence) => self.go_on(),
            _ => self.tries += 1,
        }
    }
}
