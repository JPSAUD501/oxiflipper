// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware asks in the name of a mod that is open. The mod stands until there is an answer, and can neither draw
//! one of these nor answer it. That it sends is none of them: its page said so before it opened. Whoever runs the mod lets [`question`] come with the name of the mod, and goes by the reply.

use oxiflipper_design::{
    Action, Text,
    system::{Prompt, Who},
};
use oxiflipper_ports::mods::Right;
use oxiflipper_ui::{Arrival, Both, Guest, Language, Posed, Rank, Shown};

use crate::words::{ALLOW, NO, WRITE_TO_IT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wants {
    /// For good.
    Right(Right),
    /// To write to this card. No right covers it, and another card needs another yes.
    WritesCard,
}

struct Question(Wants);

static QUESTIONS: [Question; 11] = [
    Question(Wants::Right(Right::Keyboard)),
    Question(Wants::Right(Right::AllFiles)),
    Question(Wants::Right(Right::Write)),
    Question(Wants::Right(Right::Pins)),
    Question(Wants::Right(Right::Radio)),
    Question(Wants::Right(Right::Card)),
    Question(Wants::Right(Right::Internet)),
    Question(Wants::Right(Right::Accessory)),
    Question(Wants::Right(Right::Terminal)),
    Question(Wants::Right(Right::Identity)),
    Question(Wants::WritesCard),
];

pub(crate) const GUESTS: &[&dyn Posed] = &[
    &QUESTIONS[0],
    &QUESTIONS[1],
    &QUESTIONS[2],
    &QUESTIONS[3],
    &QUESTIONS[4],
    &QUESTIONS[5],
    &QUESTIONS[6],
    &QUESTIONS[7],
    &QUESTIONS[8],
    &QUESTIONS[9],
    &QUESTIONS[10],
];

/// The question for this, in the name of a mod. There is none for a name that does not fit in it.
pub fn question(wants: Wants, name: &str) -> Option<Arrival> {
    let question = QUESTIONS.iter().find(|question| question.0 == wants)?;
    Arrival::new(question).from(name)
}

impl Question {
    /// What a program knows it by, and what it says.
    const fn words(&self) -> (&'static str, Both) {
        match self.0 {
            Wants::Right(Right::Keyboard) => {
                ("ask.keyboard", Both("Let it always type on the computer?", "Deixar sempre digitar no computador?"))
            }
            Wants::Right(Right::AllFiles) => {
                ("ask.files", Both("Let it always see your files?", "Deixar sempre ver seus arquivos?"))
            }
            Wants::Right(Right::Write) => {
                ("ask.write", Both("Let it always change your files?", "Deixar sempre mudar seus arquivos?"))
            }
            Wants::Right(Right::Pins) => {
                ("ask.pins", Both("Let it always use the pins?", "Deixar sempre usar os pinos?"))
            }
            Wants::Right(Right::Radio) => {
                ("ask.radio", Both("Let it always listen to the radio?", "Deixar sempre ouvir o rádio?"))
            }
            Wants::Right(Right::Card) => ("ask.card", Both("Let it always read cards?", "Deixar sempre ler cartões?")),
            Wants::Right(Right::Internet) => {
                ("ask.internet", Both("Let it always use the internet?", "Deixar sempre usar a internet?"))
            }
            Wants::Right(Right::Accessory) => {
                ("ask.accessory", Both("Let it always act as an accessory?", "Deixar sempre ser um acessório?"))
            }
            Wants::Right(Right::Terminal) => {
                ("ask.terminal", Both("Let it always use the terminal?", "Deixar sempre usar o terminal?"))
            }
            Wants::Right(Right::Identity) => {
                ("ask.identity", Both("Let it know which Flipper this is?", "Deixar saber qual Flipper é este?"))
            }
            // "Card" alone is the SD card on every other screen, and a yes here can end a badge.
            Wants::WritesCard => ("ask.write-card", Both("Write to the tag held here?", "Gravar na tag encostada?")),
        }
    }
}

impl Guest for Question {
    fn area(&self) -> &'static str {
        "mods"
    }

    fn rank(&self) -> Rank {
        Rank::Question
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let (name, words) = self.words();
        let yes = match self.0 {
            Wants::Right(_) => Action::hold(ALLOW.of(language)),
            Wants::WritesCard => Action::press(WRITE_TO_IT.of(language)).sends(),
        };
        let who = Who::Mod(arrival.who.as_str());
        to.prompt(name, &Prompt { who, what: words.of(language), no: NO.of(language), yes });
    }
}

impl Posed for Question {
    fn scene(&'static self) -> Arrival {
        let mut arrival = Arrival::new(self);
        arrival.who = Text::of("Weather Station");
        arrival
    }
}
