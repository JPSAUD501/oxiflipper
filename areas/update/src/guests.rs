// SPDX-License-Identifier: GPL-3.0-only

//! A program may ask for an installation, and never does one alone. This is its question.

use oxiflipper_design::{Action, Content, Icon, Name, Question, View};
use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Arrival, Guest, Language, Posed, Rank, Shown, words::common};

use crate::words::{A_MINUTE, INSTALL, INSTALL_THIS};

pub struct Installs;

/// It is about the name of the package, as its description has it.
pub static INSTALLS: Installs = Installs;

impl Guest for Installs {
    fn area(&self) -> &'static str {
        "update"
    }

    fn rank(&self) -> Rank {
        Rank::Question
    }

    fn count(&self) -> usize {
        2
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let answers = [Action::press(common::NO.of(language)), Action::press(INSTALL.of(language)).commits()];
        let question = Question {
            icon: Icon::Update,
            thing: Name(arrival.thing.as_str()),
            words: A_MINUTE.of(language),
            by: arrival.who.as_str(),
            answers: &answers,
            selected,
        };
        to.view("install.asked", &View::new(INSTALL_THIS.of(language), Content::Question(question)));
    }

    fn operation(&self) -> Option<Operation> {
        Some(Operation::UpdateInstall)
    }
}

impl Posed for Installs {
    fn scene(&'static self) -> Arrival {
        let arrival = Arrival::new(self);
        let named = arrival.clone().from("Claude").and_then(|arrival| arrival.about("Oxiflipper 1.3.0"));
        named.unwrap_or(arrival)
    }
}
