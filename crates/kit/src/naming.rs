// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Line, NameWords, NewName};

use crate::{Language, Order, With};

/// How the person wants new files to be called, on the whole device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Naming {
    pub by: NamedBy,
    /// The word that says what the file is comes before the rest, and not after it.
    pub is_word_first: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NamedBy {
    /// "Gate 25-12-2026 14.32"
    Date,
    /// "Gate blue fox"
    Words,
}

impl Default for Naming {
    fn default() -> Self {
        Self { by: NamedBy::Date, is_word_first: true }
    }
}

impl With<'_> {
    /// A name for a new file that nobody typed one for, in the way that the person chose. `word` says what it is, and may
    /// be empty. The date is in the order of the person, and with a clock that nobody set it is words. It goes into
    /// [`Ask::Name`](crate::Ask::Name) to be changed, or with its ending into
    /// [`free_file`](crate::free_file) when nobody is asked: two of the same minute have the same name.
    pub fn new_name(&mut self, word: &str) -> Line {
        let ([year, month, day], [hour, minute, _]) = (self.clock.time.date(), self.clock.time.time());
        let new = match self.naming.by {
            // Before 2001 nobody set it.
            NamedBy::Date if year > 2000 => {
                let date = match self.clock.order {
                    Order::DayMonthYear => [day, month, year],
                    Order::MonthDayYear => [month, day, year],
                    Order::YearMonthDay => [year, month, day],
                };
                NewName::Date(date, [hour, minute])
            }
            _ => {
                let words = match self.language {
                    Language::English => &NameWords::ENGLISH,
                    Language::Portuguese => &NameWords::PORTUGUESE,
                };
                NewName::Words(words, [(); 2].map(|()| self.random.below(u32::MAX)))
            }
        };
        new.of(word, self.naming.is_word_first)
    }
}
