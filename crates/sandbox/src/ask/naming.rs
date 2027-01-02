// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use oxiflipper_design::{Keyboard, Line, Text, free_name, is_same_name};
use oxiflipper_kit::{file_named, name_of};

/// What a name that is typed is for.
pub(crate) struct Naming {
    ends: Text<32>,
    /// The file that has the name now, if there is one.
    own: Option<Line>,
    /// Why there is another name than the one that was typed.
    pub(super) why: Refused,
    /// The person wants to save it, and the card has to say whether it is free.
    pub(super) is_asked: bool,
    /// How many names like it the card has already.
    taken: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    Taken,
    BadName,
}

/// What a card says of a name that was typed.
pub(super) enum Checked {
    /// Whether this file is there decides.
    Asks(Line),
    /// The file can have it.
    Free,
    /// This is the closest one that it can have, and why.
    Other(Line, Refused),
}

impl Naming {
    pub(super) fn new(ends: &str, own: Option<&str>) -> Self {
        Self { ends: Text::of(ends), own: own.map(Line::of), why: Refused::Taken, is_asked: false, taken: 0 }
    }

    pub(super) const fn ask(&mut self) {
        (self.is_asked, self.taken) = (true, 0);
    }

    /// The file is there, so it will be another one.
    pub(super) const fn is_taken(&mut self) {
        self.taken = self.taken.saturating_add(1);
    }

    /// `is_looked` is that the card does not have the file.
    pub(super) fn check(&self, typed: &str, is_looked: bool) -> Checked {
        let typed = typed.trim();
        let mut clean = Line::EMPTY;
        typed.chars().for_each(|letter| _ = clean.push(if is_in_a_name(letter) { letter } else { '-' }));
        let kept = clean.as_str().trim_end_matches(['.', ' ']);
        let is_whole = kept == typed && !kept.is_empty();
        let wanted = if kept.is_empty() { "-" } else { kept };
        // Whoever makes the names cannot wait for the card, so each one that is taken is counted.
        let asked = Cell::new(0);
        let name = free_name(wanted, |_| asked.replace(asked.get() + 1) < self.taken);
        // None is one that is too long, which the app hears of as it saves.
        let Some(name) = name else {
            return if is_whole { Checked::Free } else { Checked::Other(Line::of(wanted), Refused::BadName) };
        };
        let (ends, own) = (self.ends.as_str(), self.own.as_ref());
        let is_own = own.is_some_and(|own| is_same_name(name.as_str(), name_of(own.as_str(), ends)));
        if !is_looked
            && !is_own
            && let Ok(file) = file_named(name.as_str(), ends, own)
        {
            return Checked::Asks(file);
        }
        match (is_whole, self.taken) {
            (true, 0) => Checked::Free,
            (true, _) => Checked::Other(name, Refused::Taken),
            (false, _) => Checked::Other(name, Refused::BadName),
        }
    }

    /// Another name takes the place of the one that was typed, and the person reads why.
    pub(super) fn offer(&mut self, keyboard: &mut Keyboard, name: &str, why: Refused) {
        keyboard.offer(name);
        (self.why, self.is_asked) = (why, false);
    }
}

/// Whether a card takes this letter in the name of a file.
fn is_in_a_name(letter: char) -> bool {
    !letter.is_control() && !matches!(letter, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}
