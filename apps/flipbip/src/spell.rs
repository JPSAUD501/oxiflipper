// SPDX-License-Identifier: GPL-3.0-only

//! Finds a word by its letters, without the keyboard. The list has 2048 words, so a few choices are enough, and none of
//! them can be a mistake that is not a word. The keyboard of the firmware would keep what is typed, too.

use zeroize::Zeroizing;

use crate::phrase::{Word, word, words_from};

/// With this many words or fewer, all of them are there to choose from.
const FEW: usize = 8;
const LETTERS: usize = 26;

/// The words that begin with some letters, in groups to choose from.
#[derive(Clone)]
pub struct Spell {
    /// Where each group begins, and after them where the last one ends.
    starts: Zeroizing<[u16; LETTERS + 1]>,
    count: usize,
    /// How many letters the words have in common.
    letters: usize,
}

/// One word, or all of those that begin with these letters.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Choice {
    Word(u16),
    Letters(Word),
}

impl Spell {
    /// Before the first letter.
    pub fn start() -> Self {
        Self::among(0, 2048, 0)
    }

    fn among(from: u16, to: u16, letters: usize) -> Self {
        let mut spell = Self { starts: Zeroizing::new([to; LETTERS + 1]), count: 0, letters };
        let is_few = usize::from(to - from) <= FEW;
        let mut before = None;
        for (number, word) in (from..to).zip(words_from(from)) {
            let letter = word.as_str().as_bytes().get(letters).copied();
            if is_few || before != Some(letter) {
                spell.starts[spell.count] = number;
                spell.count += 1;
                before = Some(letter);
            }
        }
        spell
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn choice(&self, at: usize) -> Choice {
        let from = self.starts[at];
        if self.starts[at + 1] - from == 1 {
            Choice::Word(from)
        } else {
            Choice::Letters(word(from).start(self.letters + 1))
        }
    }

    /// With one more letter.
    pub fn go_on(&self, at: usize) -> Self {
        Self::among(self.starts[at], self.starts[at + 1], self.letters + 1)
    }

    /// With one letter less, and the choice that led here. None before the first letter.
    pub fn go_back(&self) -> Option<(Self, usize)> {
        let here = word(self.starts[0]);
        let mut spell = Self::start();
        for _ in 1..self.letters {
            spell = spell.go_on(spell.group_of(here.as_str()));
        }
        let selected = spell.group_of(here.as_str());
        (self.letters > 0).then_some((spell, selected))
    }

    fn group_of(&self, text: &str) -> usize {
        (1..self.count).take_while(|at| word(self.starts[*at]).as_str() <= text).last().unwrap_or(0)
    }
}
