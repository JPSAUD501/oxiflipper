// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Choice, Choosing as _, Dialog, Frame, Question, Told, Trouble};

use crate::command::STAY_QUIET;
use crate::{ANSWER, Choosing, Identity, ask};

/// How often nobody has to answer before nobody is left, and how often one tag can answer although it was sent away.
const TRIES: u8 = 3;

/// Finds all tags in the field, up to `MOST` of them. It has each one say who it is, and then sends it away.
#[derive(Debug)]
pub struct Everyone<const MOST: usize> {
    found: [Option<Identity>; MOST],
    has_more: bool,
    choosing: Choosing,
    /// The one that is to be quiet now.
    leaving: Option<Identity>,
    tries: u8,
    trouble: Option<Trouble>,
}

impl<const MOST: usize> Default for Everyone<MOST> {
    fn default() -> Self {
        let choosing = Choosing::default();
        Self { found: [None; MOST], has_more: false, choosing, leaving: None, tries: 0, trouble: None }
    }
}

impl<const MOST: usize> Everyone<MOST> {
    pub fn found(&self) -> impl Iterator<Item = &Identity> {
        self.found.iter().flatten()
    }

    /// Whether there are more than there is room for.
    pub fn has_more(&self) -> bool {
        self.has_more
    }

    fn add(&mut self, tag: Identity) {
        self.choosing = Choosing::default();
        self.leaving = Some(tag);
        if self.found().any(|known| known.uid == tag.uid) {
            // It did not hear that it has to go, or does not listen.
            self.tries += 1;
            return;
        }
        self.tries = 0;
        match self.found.iter_mut().find(|place| place.is_none()) {
            Some(place) => *place = Some(tag),
            None => self.has_more = true,
        }
    }
}

impl<const MOST: usize> Dialog<Identity> for Everyone<MOST> {
    fn chosen(&mut self, card: &Identity) {
        self.add(*card);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        match (self.trouble, self.leaving) {
            _ if self.has_more => Ask::Over,
            (Some(Trouble::Gone), _) => Ask::Over,
            (Some(trouble), _) => Ask::Fail(trouble),
            (None, Some(tag)) => {
                ask(question, tag.uid, STAY_QUIET, None);
                // Nobody answers this one.
                Ask::Send(Question::new(ANSWER))
            }
            (None, None) => {
                let listen = self.choosing.ask(question);
                Ask::Send(Question::raw(listen.within, listen.receive))
            }
        }
    }

    fn told(&mut self, told: Told<'_>) {
        if self.leaving.take().is_some() {
            return;
        }
        let answer = match told {
            Told::Checked(answer) => Some(answer),
            _ => None,
        };
        match self.choosing.learn(answer, matches!(told, Told::Silence)) {
            Choice::GoOn | Choice::TurnOff => {}
            Choice::Chosen(tag) => self.add(tag),
            Choice::Failed(trouble) => {
                self.choosing = Choosing::default();
                self.tries += 1;
                if self.tries >= TRIES {
                    self.trouble = Some(trouble);
                }
            }
        }
        if self.tries >= TRIES {
            self.trouble = self.trouble.or(Some(Trouble::Unexpected));
        }
    }
}
