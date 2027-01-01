// SPDX-License-Identifier: GPL-3.0-only

/// What an app can do in the terminal, for [`App::COMMAND`](crate::App::COMMAND).
///
/// The device has it from the package, without a byte of the app's code: its help shows the word, and with it those of
/// `parts`. When there are some, the word alone opens a command line of the app, with the word as its prompt, where each
/// line begins with one of them. It ends as every inner command line does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Command {
    /// The one that a person types. The commands of the firmware come first, so an app cannot take the place of one.
    pub word: Word<'static>,
    /// What the first word after it can be.
    pub parts: &'static [Word<'static>],
}

/// A word of a command, and what a person reads about it. The terminal is in English, as the commands of the firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word<'a> {
    /// Up to 20 small letters, digits, `_` and `-`.
    pub name: &'a str,
    /// What goes after it: `<name> [times]`.
    pub takes: &'a str,
    pub about: &'a str,
}

impl Command {
    pub const fn new(name: &'static str, takes: &'static str, about: &'static str) -> Self {
        Self { word: Word { name, takes, about }, parts: &[] }
    }

    pub const fn with_parts(self, parts: &'static [Word<'static>]) -> Self {
        Self { parts, ..self }
    }
}

impl<'a> Word<'a> {
    pub const LONGEST: usize = 20;

    pub const fn new(name: &'a str, takes: &'a str, about: &'a str) -> Self {
        Self { name, takes, about }
    }

    /// Whether a person can type it, and the terminal can find it.
    pub const fn is_right(&self) -> bool {
        let name = self.name.as_bytes();
        let mut at = 0;
        while at < name.len() {
            if !matches!(name[at], b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-') {
                return false;
            }
            at += 1;
        }
        1 <= at && at <= Self::LONGEST
    }
}
