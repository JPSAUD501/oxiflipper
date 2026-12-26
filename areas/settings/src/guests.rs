// SPDX-License-Identifier: GPL-3.0-only

//! The three things that a program may ask for and never does alone. Each is the same question as the one of the page,
//! with who wants it on it.

use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Arrival, Guest, Language, Rank, Shown};

use crate::{
    say::Short,
    show::{FORMATS, Over, RESETS, WIPES, all_of_it},
    words::*,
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
        let size = match arrival.number {
            0 => Short::default(),
            kilobytes => all_of_it(kilobytes.into(), language),
        };
        let (question, screen, thing, words) = match self {
            Self::Card => (&FORMATS, "card.format.asked", or(CARD.of(language)), size.as_str()),
            Self::Settings => (&RESETS, "reset.asked", or("Flipper"), THE_SD_CARD_STAYS.of(language)),
            Self::Everything => (&WIPES, "wipe.asked", or("Flipper"), THE_SD_CARD_GOES_TOO.of(language)),
        };
        question.show(screen, &Over { thing, words, by: arrival.who.as_str() }, selected, to, language);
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
