// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware asks in the name of a mod that is open. The mod stands until there is an answer, and can neither draw
//! one of these nor answer it. Whoever runs the mod lets [`question`] come with the name of the mod, and goes by the reply.

use oxiflipper_design::{
    Action, Text,
    system::{Prompt, Who},
};
use oxiflipper_ports::mods::Right;
use oxiflipper_ui::{Arrival, Both, Guest, Language, Rank, Shown, words::common};

use crate::words::{ALLOW, NO};

/// What a mod wants to send. No right covers it, so each has a yes of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sends {
    /// One signal, also when it repeats while it goes out. The number of the arrival is the frequency in hertz.
    Radio,
    Infrared,
    /// For as long as it is on.
    Bluetooth,
    /// It answers a reader, as a card, a tag or a contact key.
    ActsAsCard,
    /// To this card. Another one needs another yes, whatever the setting says.
    WritesCard,
    /// All that it sends until it closes. It is asked in the place of the others when the setting "Mods send" says so.
    UntilItCloses,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wants {
    /// For good.
    Right(Right),
    Sends(Sends),
}

struct Question(Wants);

static QUESTIONS: [Question; 16] = [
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
    Question(Wants::Sends(Sends::Radio)),
    Question(Wants::Sends(Sends::Infrared)),
    Question(Wants::Sends(Sends::Bluetooth)),
    Question(Wants::Sends(Sends::ActsAsCard)),
    Question(Wants::Sends(Sends::WritesCard)),
    Question(Wants::Sends(Sends::UntilItCloses)),
];

pub(crate) const GUESTS: &[&dyn Guest] = &[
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
    &QUESTIONS[11],
    &QUESTIONS[12],
    &QUESTIONS[13],
    &QUESTIONS[14],
    &QUESTIONS[15],
];

/// The question for this, in the name of a mod. There is none for a name that does not fit in it.
pub fn question(wants: Wants, name: &str) -> Option<Arrival> {
    let question = QUESTIONS.iter().find(|question| question.0 == wants)?;
    Arrival::new(question).from(name)
}

impl Question {
    /// What a program knows it by, and what it says. Where the radio sends, the frequency goes in the place of the `*`.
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
            Wants::Sends(Sends::Radio) => ("ask.send-radio", Both("Let it send on * MHz?", "Deixar enviar em * MHz?")),
            Wants::Sends(Sends::Infrared) => {
                ("ask.send-infrared", Both("Let it send by infrared?", "Deixar enviar como controle remoto?"))
            }
            Wants::Sends(Sends::Bluetooth) => {
                ("ask.send-bluetooth", Both("Let it send by Bluetooth?", "Deixar enviar por Bluetooth?"))
            }
            Wants::Sends(Sends::ActsAsCard) => {
                ("ask.act-as-card", Both("Let it act as a card?", "Deixar fazer papel de cartão?"))
            }
            Wants::Sends(Sends::WritesCard) => {
                ("ask.write-card", Both("Let it write to the card?", "Deixar escrever no cartão?"))
            }
            Wants::Sends(Sends::UntilItCloses) => {
                ("ask.send-all", Both("Let it send until it closes?", "Deixar enviar até fechar?"))
            }
        }
    }
}

/// "433.92", and all of a number that has more: "868.355".
fn megahertz(hertz: u32) -> Text<16> {
    let (whole, thousandths) = (hertz / 1_000_000, hertz / 1_000 % 1_000);
    if thousandths % 10 == 0 {
        Text::from_format(format_args!("{whole}.{:02}", thousandths / 10))
    } else {
        Text::from_format(format_args!("{whole}.{thousandths:03}"))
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
        let (before, after) = words.of(language).split_once('*').unwrap_or((words.of(language), ""));
        let what = if after.is_empty() {
            Text::<64>::of(before)
        } else {
            Text::from_format(format_args!("{before}{}{after}", megahertz(arrival.number).as_str()))
        };
        let yes = match self.0 {
            Wants::Right(_) => Action::hold(ALLOW.of(language)),
            Wants::Sends(_) => Action::press(common::SEND.of(language)).sends(),
        };
        let who = Who::Mod(arrival.who.as_str());
        to.prompt(name, &Prompt { who, what: what.as_str(), no: NO.of(language), yes });
    }

    fn scene(&'static self) -> Arrival {
        let mut arrival = Arrival::new(self).with(433_920_000);
        arrival.who = Text::of("Weather Station");
        arrival
    }
}
