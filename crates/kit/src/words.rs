// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_design::Line;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    Portuguese,
}

impl Language {
    /// Between a number and its parts: "1.5" is "1,5" in Portuguese, where "1.500" is a thousand and more.
    pub const fn point(self) -> char {
        match self {
            Self::English => '.',
            Self::Portuguese => ',',
        }
    }

    /// Numbers that were written with a dot, as this language has them.
    pub fn number(self, written: impl fmt::Display) -> Line {
        let written = Line::from_format(format_args!("{written}"));
        let mut line = Line::default();
        for letter in written.as_str().chars() {
            line.push(if letter == '.' { self.point() } else { letter });
        }
        line
    }
}

/// The same in both languages. An app has its sentences in a struct of its own and a `const` with `Both` of them, so
/// one without its translation does not compile.
#[derive(Clone, Copy, Debug)]
pub struct Both<T> {
    pub english: T,
    pub portuguese: T,
}

impl<T> Both<T> {
    pub const fn of(&self, language: Language) -> &T {
        match language {
            Language::English => &self.english,
            Language::Portuguese => &self.portuguese,
        }
    }
}

/// In what a person thinks of warmth, length and weight.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}
