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
        let mut points = Points { line: Line::default(), point: self.point() };
        // The only error is that it is full, and then it keeps the beginning.
        let _ = fmt::write(&mut points, format_args!("{written}"));
        points.line
    }
}

/// A text with this in the place of each dot.
struct Points {
    line: Line,
    point: char,
}

impl fmt::Write for Points {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let mut letters = text.chars().map(|letter| if letter == '.' { self.point } else { letter });
        if letters.all(|letter| self.line.push(letter)) { Ok(()) } else { Err(fmt::Error) }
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
        // With all the words of an app the compiler would choose between two texts again at each place that says one.
        if size_of::<T>() > size_of::<&str>() { self.apart(language) } else { self.one(language) }
    }

    #[inline(never)]
    const fn apart(&self, language: Language) -> &T {
        self.one(language)
    }

    const fn one(&self, language: Language) -> &T {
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
