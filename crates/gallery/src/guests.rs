// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself, one of each rank.

use oxiflipper_design::{
    Action, Content, Icon, Line, Message, Name, Picture, Question, View,
    system::{Prompt, Who},
};
use oxiflipper_ui::{Arrival, Guest, Posed, Rank, Shown};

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

    fn lasts(&self) -> Option<u32> {
        match self.rank {
            Rank::Notice => Some(90_000),
            Rank::Question => Some(60_000),
            Rank::Alarm => Some(600_000),
        }
    }

    /// The device turns off then, unless somebody says that it stays on.
    fn left(&self, _: &Arrival) -> Option<u32> {
        matches!(self.kind, Kind::Battery).then_some(60_000)
    }

    fn takes_right(&self) -> bool {
        matches!(self.kind, Kind::Battery)
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>) {
        let language = to.voice().language;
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
                let message = Message {
                    picture: Picture::Icon(Icon::Warning),
                    heading: say("Battery empty", "Bateria vazia"),
                    body: say("It turns off soon", "Vai desligar"),
                    progress: to.left(),
                };
                let action = Some(Action::press(say("Turn off", "Desligar")).commits());
                let right = Some(Action::press(say("Stay on", "Ficar ligado")).harmless());
                let view = View::new(say("Battery", "Bateria"), Content::Message(message));
                to.view("battery", &View { action, right, ..view });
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
}

impl Posed for Made {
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
