// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    Portuguese,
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
