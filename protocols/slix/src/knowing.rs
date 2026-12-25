// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_iso15693::{ANSWER, Named, WRITTEN, answered, ask};
use oxiflipper_nfc::{Ask, Dialog, Frame, Question, Told, Trouble};

use crate::command::{ENABLE_PRIVACY, RANDOM, SET_PASSWORD, hide};
use crate::{NXP, Password};

const TRIES: u8 = 3;

/// Tells a tag the passwords that are known, and then lets another dialog talk to it. So the same reading and the same
/// writing also reach what is behind a password.
#[derive(Debug)]
pub struct Knowing<'a, D> {
    course: Course<'a>,
    then: D,
}

/// All of it but the other dialog.
#[derive(Debug)]
struct Course<'a> {
    passwords: &'a [(Password, [u8; 4])],
    /// Puts the tag into privacy mode when all is done, with this password.
    hide_with: Option<[u8; 4]>,
    uid: [u8; 8],
    at: usize,
    random: Option<[u8; 2]>,
    tries: u8,
    /// The question that waits for its answer is one of these, and not one of the other dialog.
    is_ours: bool,
    is_hidden: bool,
    has_to_wake: bool,
}

impl<'a, D> Knowing<'a, D> {
    pub fn new(passwords: &'a [(Password, [u8; 4])], then: D) -> Self {
        let course = Course {
            passwords,
            hide_with: None,
            uid: [0; 8],
            at: 0,
            random: None,
            tries: 0,
            is_ours: false,
            is_hidden: false,
            has_to_wake: false,
        };
        Self { course, then }
    }

    /// Has the tag go silent at the end, until somebody says this password. It needs no other password for that.
    pub fn and_hide(mut self, password: [u8; 4]) -> Self {
        self.course.hide_with = Some(password);
        self
    }

    /// The password that the tag did not take, when that is what ended it.
    pub fn wrong(&self) -> Option<Password> {
        let (password, _) = self.course.passwords.get(self.course.at)?;
        (self.course.tries == TRIES).then_some(*password)
    }

    /// Whether the tag said that it is silent from now on.
    pub fn is_hidden(&self) -> bool {
        self.course.is_hidden
    }

    pub fn then(&self) -> &D {
        &self.then
    }

    pub fn into_then(self) -> D {
        self.then
    }
}

impl Course<'_> {
    /// The password that is next, and the command that takes it.
    fn next(&self) -> Option<(u8, Option<Password>, [u8; 4])> {
        match self.passwords.get(self.at) {
            Some((password, bytes)) => Some((SET_PASSWORD, Some(*password), *bytes)),
            None if self.is_hidden => None,
            None => self.hide_with.map(|bytes| (ENABLE_PRIVACY, None, bytes)),
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.tries == TRIES {
            return Ask::Fail(Trouble::Silent);
        }
        if self.has_to_wake {
            // After a wrong password the tag hears nothing until it lost the field.
            return Ask::Wake { turns_off: true };
        }
        let Some((command, password, bytes)) = self.next() else { return Ask::Over };
        let Some(random) = self.random else {
            ask(question, self.uid, RANDOM, Some(NXP));
            return Ask::Send(Question::new(ANSWER));
        };
        ask(question, self.uid, command, Some(NXP));
        if let Some(password) = password {
            question.push(password.id());
        }
        question.extend(&hide(bytes, random));
        Ask::Send(Question::new(WRITTEN))
    }

    fn told(&mut self, told: Told<'_>) {
        let answer = match told {
            Told::Checked(answer) => answered(answer),
            _ => None,
        };
        match (self.random.take(), answer) {
            (None, Some(Ok(&[low, high]))) => self.random = Some([low, high]),
            (Some(_), Some(Ok(_))) => {
                self.is_hidden = self.at == self.passwords.len();
                self.at += usize::from(!self.is_hidden);
                self.tries = 0;
            }
            _ => {
                self.tries += 1;
                self.has_to_wake = true;
            }
        }
    }
}

impl<I: Named, D: Dialog<I>> Dialog<I> for Knowing<'_, D> {
    fn chosen(&mut self, card: &I) {
        self.course.uid = card.uid();
        self.course.random = None;
        self.course.has_to_wake = false;
        // It may have lost the field, and all of them with it.
        self.course.at = 0;
        self.then.chosen(card);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        self.course.is_ours = true;
        if self.course.at < self.course.passwords.len() {
            return self.course.ask(question);
        }
        match self.then.ask(question) {
            Ask::Over => self.course.ask(question),
            other => {
                self.course.is_ours = false;
                other
            }
        }
    }

    fn told(&mut self, told: Told<'_>) {
        if self.course.is_ours { self.course.told(told) } else { self.then.told(told) }
    }
}
