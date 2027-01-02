// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Keyboard, Line, Text, free_name, is_same_name};
use oxiflipper_kit::{file_named, name_of};

/// What a name that is typed is for.
pub(crate) struct Naming {
    of: Named,
    /// Why there is another name than the one that was typed.
    pub(super) why: Refused,
    /// The person wants to save it, and the card has to say whether it is free.
    pub(super) is_asked: bool,
}

#[derive(Clone)]
struct Named {
    ends: Text<32>,
    /// The file that has the name now, if there is one.
    own: Option<Line>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    Taken,
    BadName,
}

/// A name that was typed, for whoever asks the card.
pub(crate) struct NewName {
    of: Named,
    /// With a line for each letter that a card does not take.
    name: Line,
    /// It is as it was typed.
    is_whole: bool,
}

impl Naming {
    pub(super) fn new(ends: &str, own: Option<&str>) -> Self {
        Self { of: Named { ends: Text::of(ends), own: own.map(Line::of) }, why: Refused::Taken, is_asked: false }
    }

    pub(super) fn wanted(&self, typed: &str) -> NewName {
        let typed = typed.trim();
        let mut name = Line::EMPTY;
        typed.chars().for_each(|letter| _ = name.push(if is_in_a_name(letter) { letter } else { '-' }));
        while name.as_str().ends_with(['.', ' ']) {
            name.remove(name.count() - 1);
        }
        let is_whole = name.as_str() == typed && !typed.is_empty();
        if name.as_str().is_empty() {
            name.push('-');
        }
        NewName { of: self.of.clone(), name, is_whole }
    }

    /// Another name takes the place of the one that was typed, and the person reads why.
    pub(super) fn offer(&mut self, keyboard: &mut Keyboard, name: &str, why: Refused) {
        keyboard.offer(name);
        (self.why, self.is_asked) = (why, false);
    }
}

impl NewName {
    /// The closest one that the file can have, and why it is another one. None is that it can have this one.
    /// `is_there` asks the card for a file.
    pub fn other(&self, is_there: &dyn Fn(&str) -> bool) -> Option<(Line, Refused)> {
        let Named { ends, own } = &self.of;
        let (wanted, ends, own) = (self.name.as_str(), ends.as_str(), own.as_ref());
        let is_taken = |name: &str| {
            let is_own = own.is_some_and(|own| is_same_name(name, name_of(own.as_str(), ends)));
            !is_own && file_named(name, ends, own).is_ok_and(|file| is_there(file.as_str()))
        };
        let why = if self.is_whole { Refused::Taken } else { Refused::BadName };
        match free_name(wanted, is_taken) {
            Some(name) if self.is_whole && name.as_str() == wanted => None,
            Some(name) => Some((name, why)),
            // It is too long, which the app hears of as it saves.
            None if self.is_whole => None,
            None => Some((self.name.clone(), why)),
        }
    }
}

/// Whether a card takes this letter in the name of a file.
fn is_in_a_name(letter: char) -> bool {
    !letter.is_control() && !matches!(letter, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}
