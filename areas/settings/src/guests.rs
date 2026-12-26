// SPDX-License-Identifier: GPL-3.0-only

//! The three things that a program may ask for and never does alone. Each is the same question as the one of the page,
//! with who wants it on it.

use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Arrival, Both, Guest, Language, Rank, Shown, words::card};

use crate::{
    say::Short,
    show::{Asked, all_of_it},
};

pub(crate) enum Erases {
    /// The number of the arrival is how many kilobytes are on it, when that is known.
    Card,
    Settings,
    Everything,
}

pub(crate) static CARD_FORMAT: Erases = Erases::Card;
pub(crate) static RESET: Erases = Erases::Settings;
pub(crate) static WIPE: Erases = Erases::Everything;

/// The question for the same thing, when who wants it has other words for it than ours: an old message, or a command that
/// was typed. There is none for any other operation, or when the name does not fit.
pub fn question(operation: Operation, by: &str) -> Option<Arrival> {
    let guest = [&CARD_FORMAT, &RESET, &WIPE].into_iter().find(|guest| guest.operation() == Some(operation))?;
    Arrival::new(guest).from(by)
}

impl Guest for Erases {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Question
    }

    fn count(&self) -> usize {
        2
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        // Whoever lets it come may not know what it is called.
        let or =
            |without: &'static str| if arrival.thing.as_str().is_empty() { without } else { arrival.thing.as_str() };
        let by = arrival.who.as_str();
        match self {
            Self::Card => {
                let words = match arrival.number {
                    0 => Short::default(),
                    kilobytes => all_of_it(kilobytes.into(), language),
                };
                let question = Asked::format(or(card::TITLE.of(language)), words.as_str(), by);
                question.show("card.format.asked", selected, to, language);
            }
            Self::Settings => {
                let words = Both("The SD card stays", "O cartão fica").of(language);
                Asked::reset(or("Flipper"), words, by).show("reset.asked", selected, to, language);
            }
            Self::Everything => {
                let words = Both("The SD card goes too", "O cartão também").of(language);
                Asked::wipe(or("Flipper"), words, by).show("wipe.asked", selected, to, language);
            }
        }
    }

    fn operation(&self) -> Option<Operation> {
        Some(match self {
            Self::Card => Operation::CardFormat,
            Self::Settings => Operation::DeviceReset,
            Self::Everything => Operation::DeviceWipe,
        })
    }

    fn scene(&'static self) -> Arrival {
        let (thing, number) = match self {
            Self::Card => ("CARTAO", 19_500_000),
            Self::Settings | Self::Everything => ("Xamo", 0),
        };
        let arrival = Arrival::new(self).with(number);
        let named = arrival.clone().from("Claude").and_then(|arrival| arrival.about(thing));
        named.unwrap_or(arrival)
    }
}
