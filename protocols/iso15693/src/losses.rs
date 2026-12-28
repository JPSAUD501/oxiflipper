// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Told;

/// How often a question is asked before the tag is given another chance.
const TRIES: u8 = 3;

/// How often a question came to nothing.
///
/// A tag may be silent about what it does not know, so silence can be an answer. It is one only from a tag that is surely
/// still there, and only when nothing at all was heard. Noise is an answer that got lost.
#[derive(Clone, Copy, Default, Debug)]
pub struct Losses {
    tries: u8,
    was_heard: bool,
    has_woken: bool,
}

/// What to do about a question before it is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Ask,
    /// Choose the tag again, which it only survives when it is there.
    Wake,
    /// It stays silent.
    Silent,
    /// It said something, and nobody knows what.
    Lost,
}

impl Losses {
    /// The tag was chosen.
    pub fn start(&mut self) {
        self.tries = 0;
    }

    /// This was no answer.
    pub fn add(&mut self, told: Told<'_>) {
        self.tries += 1;
        self.was_heard |= !matches!(told, Told::Silence);
    }

    pub fn step(&mut self) -> Next {
        if self.tries < TRIES {
            return Next::Ask;
        }
        if !self.has_woken {
            self.has_woken = true;
            return Next::Wake;
        }
        if self.was_heard { Next::Lost } else { Next::Silent }
    }

    /// Something was answered, or the next question is another one.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The same, for a question to which silence says nothing. The tag gets no other chance before it says something.
    pub fn go_on(&mut self) {
        (self.tries, self.was_heard) = (0, false);
    }
}
