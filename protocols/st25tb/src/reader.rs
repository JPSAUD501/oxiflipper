// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Cycles, Dialog, Frame, Question, Told, Trouble};

use crate::choosing::ANSWER;
use crate::memory::Places;
use crate::{Identity, Memory, Place, command};

/// How long a card needs to write a counter, the slowest of all, from the end of the command.
const WRITING: Cycles = Cycles::millis(7);

/// How often a block is asked for before the field goes off, how often after that, and how often it is written.
const TRIES: u8 = 3;

/// Counts how often the card did not answer, and says when to give up.
#[derive(Default, Debug)]
struct Patience {
    tries: u8,
    was_woken: bool,
    trouble: Option<Trouble>,
}

impl Patience {
    fn lose(&mut self, told: Told<'_>) {
        self.tries += 1;
        self.trouble = Some(match told {
            Told::Checked(_) => Trouble::Unexpected,
            Told::Raw(_) | Told::Broken => Trouble::Damaged,
            Told::Silence => Trouble::Silent,
        });
    }

    /// What there is to do instead of asking once more.
    fn end(&mut self) -> Option<Ask> {
        let trouble = self.trouble.filter(|_| self.tries >= TRIES)?;
        if self.was_woken {
            return Some(Ask::Fail(trouble));
        }
        self.tries = 0;
        self.was_woken = true;
        Some(Ask::Wake { turns_off: true })
    }
}

fn read(place: Place, question: &mut Frame) -> Question {
    question.extend(&[command::READ, place.address()]);
    Question::new(ANSWER)
}

/// Reads all blocks of a card. What was read until the card left stays.
#[derive(Default, Debug)]
pub struct Reading {
    memory: Option<Memory>,
    patience: Patience,
}

impl Reading {
    /// None is before a card was chosen, and for a chip that [nobody knows](Identity::model).
    pub fn memory(&self) -> Option<&Memory> {
        self.memory.as_ref()
    }

    pub fn into_memory(self) -> Option<Memory> {
        self.memory
    }
}

impl Dialog<Identity> for Reading {
    fn chosen(&mut self, card: &Identity) {
        if self.memory.is_none() {
            self.memory = card.model().map(|model| Memory::new(*card, model));
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        let Some(memory) = &self.memory else { return Ask::Fail(Trouble::OtherKind) };
        let Some(next) = memory.missing().next() else { return Ask::Over };
        self.patience.end().unwrap_or_else(|| Ask::Send(read(next, question)))
    }

    fn told(&mut self, told: Told<'_>) {
        let Some(memory) = &mut self.memory else { return };
        let next = memory.missing().next();
        match (told, next) {
            (Told::Checked(&[a, b, c, d]), Some(next)) => {
                memory.set(next, [a, b, c, d]);
                self.patience = Patience::default();
            }
            _ => self.patience.lose(told),
        }
    }
}

/// Writes blocks to a card, one after the other, and reads each of them back.
///
/// A card does not say whether it wrote. It keeps what it has when a block is locked, when a counter would go up, or when a
/// bit that can be written once would come back. That is what [`refused`](Self::refused) has in the end.
#[derive(Debug)]
pub struct Writing {
    wanted: Memory,
    left: Places,
    done: Places,
    refused: Places,
    is_other_model: bool,
    step: Step,
    writes: u8,
    patience: Patience,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// A block that already is as it should be is not written.
    Look,
    Write,
    Check,
}

impl Writing {
    /// Writes these places of a memory. One that is not known there is left out.
    ///
    /// What the [system block](Place::System) locks stays locked for ever, so it is only written when it is one of them.
    pub fn new(wanted: Memory, places: impl IntoIterator<Item = Place>) -> Self {
        let mut left = Places::none();
        places.into_iter().filter(|place| wanted.get(*place).is_some()).for_each(|place| left.add(place));
        Self {
            wanted,
            left,
            done: Places::none(),
            refused: Places::none(),
            is_other_model: false,
            step: Step::Look,
            writes: 0,
            patience: Patience::default(),
        }
    }

    /// What was read back from the card as it should be.
    pub fn done(&self) -> impl Iterator<Item = Place> {
        self.wanted.model.places().filter(|place| self.done.has(*place))
    }

    /// What the card did not take.
    pub fn refused(&self) -> impl Iterator<Item = Place> {
        self.wanted.model.places().filter(|place| self.refused.has(*place))
    }

    /// What it did not get to. The first of them can have been written, when the card left right then.
    pub fn left(&self) -> impl Iterator<Item = Place> {
        let is_over = |place| self.done.has(place) || self.refused.has(place);
        self.wanted.model.places().filter(move |place| self.left.has(*place) && !is_over(*place))
    }

    fn now(&self) -> Option<(Place, [u8; 4])> {
        let place = self.left().next()?;
        Some((place, self.wanted.get(place)?))
    }
}

impl Dialog<Identity> for Writing {
    fn chosen(&mut self, card: &Identity) {
        self.is_other_model = card.model() != Some(self.wanted.model);
        // The last command can have been carried out or not.
        self.step = Step::Look;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.is_other_model {
            return Ask::Fail(Trouble::OtherKind);
        }
        let Some((place, bytes)) = self.now() else { return Ask::Over };
        if let Some(end) = self.patience.end() {
            return end;
        }
        Ask::Send(match self.step {
            Step::Look => read(place, question),
            Step::Write => {
                question.extend(&[command::WRITE, place.address()]);
                question.extend(&bytes);
                Question::new(ANSWER)
            }
            Step::Check => Question { pause: WRITING, ..read(place, question) },
        })
    }

    fn told(&mut self, told: Told<'_>) {
        if self.step == Step::Write {
            // No card answers this. Whatever was heard, only a look says what it did.
            self.step = Step::Check;
            return;
        }
        let Some((place, wanted)) = self.now() else { return };
        let Told::Checked(&[a, b, c, d]) = told else { return self.patience.lose(told) };
        self.patience = Patience::default();
        if [a, b, c, d] == wanted {
            self.done.add(place);
        } else if self.writes == TRIES {
            self.refused.add(place);
        } else {
            // The command before can have been lost on its way.
            self.writes += 1;
            self.step = Step::Write;
            return;
        }
        self.writes = 0;
        self.step = Step::Look;
    }
}
