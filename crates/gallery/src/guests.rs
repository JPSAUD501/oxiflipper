// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself, one of each rank.

use oxiflipper_design::{
    Action, Content, Icon, Line, Message, Name, Picture, Question, View,
    system::{Prompt, Who},
};
use oxiflipper_ui::{Arrival, Guest, Language, Rank, Shown};

use crate::say;

/// A program wants to work with this device.
pub static PAIRING: Made = Made { rank: Rank::Question, kind: Kind::Pairing };
/// A program wants to do what only the person can say yes to.
pub static FORMAT: Made = Made { rank: Rank::Question, kind: Kind::Format };
pub static BATTERY: Made = Made { rank: Rank::Notice, kind: Kind::Battery };
pub static ALARM: Made = Made { rank: Rank::Alarm, kind: Kind::Alarm };

pub struct Made {
    rank: Rank,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Pairing,
    Format,
    Battery,
    Alarm,
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
}

impl Guest for Made {
    fn area(&self) -> &'static str {
        "gallery"
    }

    fn rank(&self) -> Rank {
        self.rank
    }

    fn count(&self) -> usize {
        if matches!(self.kind, Kind::Format) { 2 } else { 1 }
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let say = |english, portuguese| say(language, english, portuguese);
        match self.kind {
            Kind::Pairing => {
                let digits = Line::from_format(format_args!("{:04}", arrival.number));
                let prompt = Prompt {
                    who: Who::Program { name: arrival.who.as_str(), digits: digits.as_str() },
                    what: say("wants to use this Flipper", "quer usar este Flipper"),
                    no: say("No", "Não"),
                    yes: Action::press(say("Allow", "Permitir")),
                };
                to.prompt("pairing", &prompt);
            }
            Kind::Format => {
                let answers = &[Action::press(say("Keep", "Manter")), Action::press(say("Format", "Formatar"))];
                let thing = Name(arrival.thing.as_str());
                let by = arrival.who.as_str();
                let question = Question { icon: Icon::Warning, thing, words: "", by, answers, selected };
                to.view(
                    "format",
                    &View::new(say("Format the card?", "Formatar o cartão?"), Content::Question(question)),
                );
            }
            Kind::Battery => {
                let content =
                    message(Icon::Warning, say("Battery low", "Bateria fraca"), say("Plug it in", "Ligue na tomada"));
                let action = Some(Action::press(say("Close", "Fechar")).harmless());
                to.view("battery", &View { action, ..View::new(say("Battery", "Bateria"), content) });
            }
            Kind::Alarm => {
                let picture = Picture::Number(arrival.thing.as_str());
                let content = Content::Message(Message { picture, heading: "", body: "", progress: None });
                let action = Some(Action::press(say("Stop", "Parar")));
                let back = Some(say("9 min more", "Mais 9 min"));
                let title = say("Friday, 25 December", "Sexta, 25 de dezembro");
                to.view("alarm", &View { action, back, ..View::new(title, content) });
            }
        }
    }

    fn scene(&'static self) -> Arrival {
        let arrival = Arrival::new(self);
        match self.kind {
            Kind::Battery => Some(arrival),
            Kind::Alarm => arrival.about("07:00"),
            Kind::Pairing => arrival.with(4821).from("Claude Code"),
            Kind::Format => arrival.from("Claude Code").and_then(|arrival| arrival.about("SANDISK")),
        }
        .expect("they are short")
    }
}
