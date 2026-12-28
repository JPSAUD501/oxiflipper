// SPDX-License-Identifier: GPL-3.0-only

//! The name of something new that nobody typed one for. Every area takes it from here, so that all of them follow the
//! same settings.

use core::cell::Cell;

use oxiflipper_design::{Line, NameWords, NewName, free_name};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Stamp;

use crate::{
    Language, Settings,
    settings::{DateOrder, NamesBy},
};

/// How the person wants what is new to be called. It is small, so that it goes with a piece of work to where the time
/// and the card are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct NewNames {
    by: NamesBy,
    is_word_first: bool,
    order: DateOrder,
    language: Language,
}

impl NewNames {
    /// As the device comes, for an area that did not hear of the settings yet.
    pub const START: Self =
        Self { by: NamesBy::Date, is_word_first: true, order: DateOrder::DayFirst, language: Language::English };

    pub const fn of(settings: &Settings) -> Self {
        let Settings { names, clock, language, .. } = settings;
        Self { by: names.by, is_word_first: names.word_first, order: clock.date, language: *language }
    }

    /// "Gate 25-12-2026 14.32" or "Gate blue fox". `word` says what the thing is, `when` is the moment it is from, and
    /// `now` is the count of milliseconds that a clock always has, which picks the words. A clock that nobody set has no
    /// date to give, so there it is words too. Whether something has the name already is for [`first_free`] to find out.
    pub fn name(self, word: &str, when: Stamp, now: u64) -> Line {
        let Stamp { year, month, day, hour, minute, .. } = when;
        let (month, day) = (u16::from(month), u16::from(day));
        let new = match self.by {
            NamesBy::Date if when.is_known() => {
                let date = match self.order {
                    DateOrder::DayFirst => [day, month, year],
                    DateOrder::MonthFirst => [month, day, year],
                    DateOrder::YearFirst => [year, month, day],
                };
                NewName::Date(date, [hour, minute])
            }
            _ => {
                let words = match self.language {
                    Language::English => &NameWords::ENGLISH,
                    Language::Portuguese => &NameWords::PORTUGUESE,
                };
                let picks = spread(now);
                NewName::Words(words, [picks as u32, (picks >> 32) as u32])
            }
        };
        new.of(word, self.is_word_first)
    }

    /// In the language of the person: what is said beside the names is in it too.
    pub const fn language(self) -> Language {
        self.language
    }
}

/// Two moments that follow each other give words that have nothing to do with each other. These are the last steps of
/// SplitMix64.
const fn spread(now: u64) -> u64 {
    let mixed = now.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mixed = (mixed ^ mixed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ mixed >> 31
}

/// This name, or the first one with a number that nothing has, as [`free_name`] gives them. The card has to be asked for
/// each of them. `wanted` may have its folder before it, which stays as it is, and the ending of a file after it. There
/// is none when this can be no name, or when a thousand of them are taken.
pub async fn first_free<E>(
    wanted: &str,
    mut is_taken: impl AsyncFnMut(&str) -> Result<bool, E>,
) -> Result<Option<Line>, E> {
    let (folder, wanted) = wanted.split_at(wanted.rfind('/').map_or(0, |at| at + 1));
    for taken in 0..1000 {
        let asked = Cell::new(0);
        let Some(name) = free_name(wanted, |_| asked.replace(asked.get() + 1) < taken) else { break };
        let path = Line::from_format(format_args!("{folder}{}", name.as_str()));
        if path.as_str().len() < folder.len() + name.as_str().len() {
            break;
        }
        if !is_taken(path.as_str()).await? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: Stamp = Stamp { year: 2026, month: 12, day: 5, hour: 4, minute: 32, second: 58 };

    #[test]
    fn a_date_is_in_the_order_of_the_person() {
        let mut settings = Settings::default();
        for (order, name) in [
            (DateOrder::DayFirst, "Gate 05-12-2026 04.32"),
            (DateOrder::MonthFirst, "Gate 12-05-2026 04.32"),
            (DateOrder::YearFirst, "Gate 2026-12-05 04.32"),
        ] {
            settings.clock.date = order;
            assert_eq!(NewNames::of(&settings).name("Gate", WHEN, 0).as_str(), name);
        }
    }

    #[test]
    fn without_a_clock_that_was_set_there_are_words_and_no_date() {
        let naming = NewNames::of(&Settings::default());
        for when in [Stamp::EARLIEST, Stamp { year: 2000, ..WHEN }] {
            let [one, other] = [1000, 1001].map(|now| naming.name("Gate", when, now));
            assert!(one != other && one.as_str().starts_with("Gate ") && !one.as_str().contains(char::is_numeric));
        }
    }
}
