// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself when a phone, a computer or a program wants something. Whoever has the links lets each one come,
//! and hears from the shell what the person said: a no ends the pairing or the connection, and does not only close the
//! screen.

use oxiflipper_design::{
    Action, Content, Icon, Label, Message, Name, Picture, Progress, Question, Signal, Text, View,
    system::{Prompt, Who},
};
use oxiflipper_ports::LinkWay;
use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Arrival, Both, Guest, Language, REFUSED_FOR, Rank, Shown, Spot, words::common};

use crate::words::{
    BLUETOOTH, BY_CABLE, CLOSE, COMPUTER, FORGET, FORGET_IT, FORGET_THEM, GOT_IT, KEEP, STOPPED, name_or, paired,
};

const NEW_DEVICE: Both = Both("New device", "Novo aparelho");
const TYPE_IT: Both = Both("Type it there", "Digite lá");
const ON_THE_PHONE: Both = Both("On the phone or PC", "No celular ou PC");
const CANCEL: Both = Both("Cancel", "Cancelar");
const SAME_DIGITS: Both = Both("Does it show this?", "Ele mostra isto?");
const PAIR: Both = Both("Pair", "Parear");
/// The same digits have to be on both displays, so this comes before what the yes gives.
const FOR_GOOD: Both =
    Both("Does it show this? It may always act for you", "Ele mostra isto? Poderá sempre agir por você");
const IN_ITS_PLACE: Both =
    Both("Does it show this? It replaces the old one", "Ele mostra isto? Fica no lugar do antigo");
const UNTIL_UNPLUGGED: Both =
    Both("Let this PC use the Flipper until you unplug it?", "Deixar este PC usar o Flipper até tirar o cabo?");
const PAIRED: Both = Both("Paired", "Pareado");
const HOW_TO_STOP: Both = Both("Back stops it at any time", "Voltar interrompe tudo");
const NOT_PAIRED: Both = Both("Not paired", "Não pareou");
const TRY_AGAIN: Both = Both("Try again on the phone or PC", "Tente de novo no celular ou PC");
const NO_ROOM: Both = Both("No room for it", "Não cabe mais");
const FORGET_ONE: Both = Both("Forget one in Connection", "Esqueça um em Conexão");
const LOST: Both = Both("The pairings were lost", "Os pareados sumiram");
const PAIR_AGAIN: Both = Both("Pair each one again", "Pareie cada um de novo");
const CONNECTED: Both = Both("Connected", "Conectado");
const WAITING: Both = Both("Waiting for a command", "Esperando um comando");
const USING_NFC: Both = Both("Using the NFC", "Usando o NFC");
const CONNECTION_LOST: Both = Both("Connection lost", "Conexão perdida");

/// It counts down, so that whoever stopped a program in fright sees that this is over soon, and that it is not for good.
fn again_in(seconds: u32, language: Language) -> Text<48> {
    match language {
        Language::English => Text::from_format(format_args!("It can act again in {seconds} s")),
        Language::Portuguese => Text::from_format(format_args!("Pode agir de novo em {seconds} s")),
    }
}

/// What happened on a link, for the screen that says it. A name is what the other side calls itself.
#[derive(Clone, Copy, Debug)]
pub enum Coming<'a> {
    /// A phone or computer wants the code of this display. Back is the only answer: the yes is what the person types
    /// there. It is withdrawn when the other side decided.
    Code {
        name: &'a str,
        code: u32,
    },
    /// The other side shows six digits too.
    Compare {
        name: &'a str,
        code: u32,
    },
    /// A program wants to act for good. The digits are those that it shows itself.
    Pair {
        name: &'a str,
        digits: u32,
        is_known: bool,
    },
    /// A program that cannot say who it is, on the cable, wants more than to read what the device is.
    Old,
    /// A phone or a computer is in.
    Paired {
        name: &'a str,
    },
    /// A program is in for good.
    LetIn {
        name: &'a str,
    },
    /// Whatever is on the cable is in until it comes out.
    Allowed,
    NotPaired,
    /// The radio stack or the list of programs is full.
    NoRoom,
    /// The file of pairings is broken.
    PairingsLost,
    /// Back stopped it.
    Stopped {
        name: &'a str,
    },
    /// The link ended in the middle of something.
    ConnectionLost {
        name: &'a str,
        way: LinkWay,
    },
    /// See [`question`](crate::question).
    Forget {
        by: &'a str,
        name: &'a str,
    },
    ForgetAll {
        by: &'a str,
        count: u32,
    },
}

impl Coming<'_> {
    /// There is none when a name does not fit.
    pub fn arrival(self) -> Option<Arrival> {
        let of = |visit: &'static Visit, name: &str| Arrival::new(visit).from(name);
        match self {
            Self::Code { name, code } => Some(of(&Visit::Code, name)?.with(code)),
            Self::Compare { name, code } => Some(of(&Visit::Compare, name)?.with(code)),
            Self::Pair { name, digits, is_known: false } => Some(of(&Visit::Pair, name)?.with(digits)),
            Self::Pair { name, digits, is_known: true } => Some(of(&Visit::PairAgain, name)?.with(digits)),
            Self::Old => of(&Visit::Old, ""),
            Self::Paired { name } => of(&Visit::Paired, name),
            Self::LetIn { name } => of(&Visit::LetIn, name),
            Self::Allowed => of(&Visit::Allowed, ""),
            Self::NotPaired => of(&Visit::NotPaired, ""),
            Self::NoRoom => of(&Visit::NoRoom, ""),
            Self::PairingsLost => of(&Visit::PairingsLost, ""),
            Self::Stopped { name } => Some(of(&Visit::Stopped, name)?.with(REFUSED_FOR / 1000)),
            Self::ConnectionLost { name, way } => Some(of(&Visit::ConnectionLost, name)?.with(number(way))),
            Self::Forget { by, name } => of(&Visit::Forget, by)?.about(name),
            Self::ForgetAll { by, count } => Some(of(&Visit::Forget, by)?.with(count)),
        }
    }
}

const fn number(way: LinkWay) -> u32 {
    match way {
        LinkWay::Cable => 0,
        LinkWay::Bluetooth => 1,
    }
}

const fn icon(number: u32) -> Icon {
    if number == 0 { Icon::Usb } else { Icon::Bluetooth }
}

/// The screens of [`Coming`].
pub(crate) enum Visit {
    Code,
    Compare,
    Pair,
    PairAgain,
    Old,
    Paired,
    LetIn,
    Allowed,
    NotPaired,
    NoRoom,
    PairingsLost,
    Stopped,
    ConnectionLost,
    Forget,
}

pub(crate) const VISITS: &[&dyn Guest] = &[
    &Visit::Code,
    &Visit::Compare,
    &Visit::Pair,
    &Visit::PairAgain,
    &Visit::Old,
    &Visit::Paired,
    &Visit::LetIn,
    &Visit::Allowed,
    &Visit::NotPaired,
    &Visit::NoRoom,
    &Visit::PairingsLost,
    &Acting::WAITS,
    &Acting::USES_NFC,
    &Visit::Stopped,
    &Visit::ConnectionLost,
    &Visit::Forget,
];

impl Guest for Visit {
    fn area(&self) -> &'static str {
        crate::NAME
    }

    fn rank(&self) -> Rank {
        match self {
            Self::Compare | Self::Pair | Self::PairAgain | Self::Old | Self::Forget => Rank::Question,
            _ => Rank::Notice,
        }
    }

    fn lasts(&self) -> Option<u32> {
        match self {
            // The phone gives up then.
            Self::Code | Self::Compare => Some(30_000),
            Self::Pair | Self::PairAgain | Self::Old | Self::Forget => Some(60_000),
            Self::Paired | Self::Allowed => Some(1_000),
            // What it says is over when it may act again.
            Self::Stopped => Some(REFUSED_FOR),
            Self::LetIn | Self::NotPaired | Self::NoRoom | Self::PairingsLost | Self::ConnectionLost => None,
        }
    }

    fn signal(&self) -> Signal {
        match self {
            Self::Paired | Self::LetIn | Self::Allowed => Signal::Done,
            Self::NotPaired | Self::NoRoom | Self::PairingsLost | Self::ConnectionLost => Signal::Failed,
            _ => Signal::Attention,
        }
    }

    fn counts_down(&self) -> bool {
        matches!(self, Self::Stopped)
    }

    fn count(&self) -> usize {
        if matches!(self, Self::Forget) { 2 } else { 1 }
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let (who, number) = (arrival.who.as_str(), arrival.number);
        let six = Text::<8>::from_format(format_args!("{:03} {:03}", number / 1000 % 1000, number % 1000));
        let six = six.as_str();
        let named = |ours: Both| -> Label<'_> { if who.is_empty() { say(ours).into() } else { Name(who).into() } };
        let message = |picture, heading, body| {
            Content::Message(Message { picture, heading: say(heading), body: say(body), progress: None })
        };
        let nothing = Both("", "");
        let check = |heading, body| message(Picture::Icon(Icon::Check), heading, body);
        let press = |words| Some(Action::press(say(words)));
        let warning = |heading, body, does| {
            let content = message(Picture::Icon(Icon::Warning), heading, body);
            View { action: press(does), ..View::new(say(BLUETOOTH), content) }
        };
        match self {
            Self::Code => {
                let view = View::new(named(NEW_DEVICE), message(Picture::Number(six), TYPE_IT, ON_THE_PHONE));
                to.view("code", &View { back: Some(say(CANCEL)), ..view });
            }
            Self::Compare => {
                let who = Who::Device { name: name_or(who, NEW_DEVICE, language), digits: six };
                let yes = Action::press(say(PAIR)).commits();
                to.prompt("compare", &Prompt { who, what: say(SAME_DIGITS), no: say(common::NO), yes });
            }
            Self::Pair | Self::PairAgain => {
                let digits = Text::<8>::from_format(format_args!("{number:04}"));
                let (name, what) = match self {
                    Self::Pair => ("pair", FOR_GOOD),
                    _ => ("pair.again", IN_ITS_PLACE),
                };
                let who = Who::Program { name: name_or(who, COMPUTER, language), digits: digits.as_str() };
                to.prompt(
                    name,
                    &Prompt { who, what: say(what), no: say(common::NO), yes: Action::hold(say(common::ALLOW)) },
                );
            }
            Self::Old => {
                let yes = Action::press(say(common::ALLOW)).commits();
                let what = say(UNTIL_UNPLUGGED);
                to.prompt("old", &Prompt { who: Who::Cable(say(BY_CABLE)), what, no: say(common::NO), yes });
            }
            Self::Paired => to.view("done", &View::new(named(NEW_DEVICE), check(PAIRED, nothing))),
            Self::LetIn => {
                let view = View::new(named(COMPUTER), check(PAIRED, HOW_TO_STOP));
                to.view("done.program", &View { action: press(GOT_IT), ..view });
            }
            Self::Allowed => to.view("done.cable", &View::new(say(COMPUTER), check(common::ALLOWED, nothing))),
            Self::NotPaired => to.view("failed", &warning(NOT_PAIRED, TRY_AGAIN, CLOSE)),
            Self::NoRoom => to.view("failed.full", &warning(NO_ROOM, FORGET_ONE, common::OPEN)),
            Self::PairingsLost => to.view("failed.lost", &warning(LOST, PAIR_AGAIN, CLOSE)),
            Self::Stopped => {
                let (again, left) = (again_in(number, language), number * 100_000 / REFUSED_FOR);
                let progress = Some(Progress::Paused(left.min(100) as u8));
                let (picture, heading) = (Picture::Icon(Icon::Stop), say(STOPPED));
                let content = Content::Message(Message { picture, heading, body: again.as_str(), progress });
                // Whoever wants it gone for good does not have to look for it.
                let (action, more) = (press(GOT_IT), Some(say(FORGET)));
                to.view("stopped", &View { action, more, ..View::new(named(COMPUTER), content) });
            }
            Self::ConnectionLost => {
                let picture = Picture::Icon(icon(number));
                let view = View::new(named(COMPUTER), message(picture, CONNECTION_LOST, nothing));
                to.view("acting.lost", &View { action: press(CLOSE), ..view });
            }
            Self::Forget => {
                let all = paired(number as usize, language);
                let (title, thing) = match number {
                    0 => (FORGET_IT, name_or(arrival.thing.as_str(), COMPUTER, language)),
                    _ => (FORGET_THEM, all.as_str()),
                };
                let answers = [Action::press(say(KEEP)), Action::press(say(FORGET))];
                let thing = Name(thing);
                let question = Question { icon: Icon::Trash, thing, words: "", by: who, answers: &answers, selected };
                to.view("forget.asked", &View::new(say(title), Content::Question(question)));
            }
        }
    }

    fn more(&self, arrival: &Arrival) -> Option<Spot> {
        let about = oxiflipper_design::Line::of(arrival.who.as_str());
        matches!(self, Self::Stopped).then(|| Spot::new("connection.forget").about(about))
    }

    fn opens(&self, _: &Arrival) -> Option<Spot> {
        matches!(self, Self::NoRoom).then(|| Spot::new(crate::NAME))
    }

    fn is_followed(&self) -> bool {
        self.rank() == Rank::Question
    }

    fn operation(&self) -> Option<Operation> {
        matches!(self, Self::Forget).then_some(Operation::ConnectionForget)
    }

    fn scene(&'static self) -> Arrival {
        const PHONE: &str = "Pixel da Ana";
        const PROGRAM: &str = "claude-pc";
        let coming = match self {
            Self::Code => Coming::Code { name: "", code: 48_213 },
            Self::Compare => Coming::Compare { name: PHONE, code: 48_213 },
            Self::Pair => Coming::Pair { name: PROGRAM, digits: 4821, is_known: false },
            Self::PairAgain => Coming::Pair { name: PROGRAM, digits: 4821, is_known: true },
            Self::Old => Coming::Old,
            Self::Paired => Coming::Paired { name: PHONE },
            Self::LetIn => Coming::LetIn { name: PROGRAM },
            Self::Allowed => Coming::Allowed,
            Self::NotPaired => Coming::NotPaired,
            Self::NoRoom => Coming::NoRoom,
            Self::PairingsLost => Coming::PairingsLost,
            Self::Stopped => Coming::Stopped { name: PROGRAM },
            Self::ConnectionLost => Coming::ConnectionLost { name: PHONE, way: LinkWay::Bluetooth },
            Self::Forget => Coming::Forget { by: PROGRAM, name: PHONE },
        };
        coming.arrival().unwrap_or_else(|| Arrival::new(self))
    }
}

/// The one screen for a phone, a computer or a program that does something here and has no screen of its own for it. An
/// area only gives the line of what it does. It is there for as long as that goes on, and a no is the person who stops it.
pub struct Acting {
    /// It begins with "acting".
    pub name: &'static str,
    pub body: Both,
    /// Something comes in from there, and does not go out.
    pub comes_in: bool,
    /// [`Signal::Sending`] when something goes out of the device, and [`Signal::Working`] when not.
    pub signal: Signal,
}

impl Acting {
    /// It is there, and does nothing yet.
    pub const WAITS: Self = Self { name: "acting", body: WAITING, comes_in: true, signal: Signal::Working };
    pub const USES_NFC: Self = Self { name: "acting.nfc", body: USING_NFC, comes_in: false, signal: Signal::Sending };

    /// There is none when the name does not fit.
    pub fn arrival(&'static self, name: &str, way: LinkWay) -> Option<Arrival> {
        Some(Arrival::new(self).from(name)?.with(number(way)))
    }
}

impl Guest for Acting {
    fn area(&self) -> &'static str {
        crate::NAME
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn signal(&self) -> Signal {
        self.signal
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let icon = icon(arrival.number);
        let picture = if self.comes_in { Picture::Receiving(icon) } else { Picture::Emitting(icon) };
        let (heading, body) = (CONNECTED.of(language), self.body.of(language));
        let content = Content::Message(Message { picture, heading, body, progress: None });
        let title: Label<'_> = match arrival.who.as_str() {
            "" => COMPUTER.of(language).into(),
            name => Name(name).into(),
        };
        to.view(self.name, &View { back: Some(common::STOP.of(language)), ..View::new(title, content) });
    }

    fn scene(&'static self) -> Arrival {
        self.arrival("Pixel da Ana", LinkWay::Bluetooth).unwrap_or_else(|| Arrival::new(self))
    }
}
