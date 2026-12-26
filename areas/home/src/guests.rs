// SPDX-License-Identifier: GPL-3.0-only

//! What the device itself has to say, over whatever the person sees. Whoever has the battery, the clock and the pins lets
//! each one come, and does what was answered.

use crate::gifts::First;
use oxiflipper_design::{Act, Action, Content, Icon, Line, Message, Picture, Signal, View};
use oxiflipper_ui::{Arrival, Both, Guest, Language, Rank, Shown, Spot, words::common};

const BATTERY: Both = Both("Battery", "Bateria");
const LOW: Both = Both("Battery low", "Bateria fraca");
const PLUG_IT_IN: Both = Both("Plug it in", "Ligue na tomada");
const EMPTY: Both = Both("Battery empty", "Bateria vazia");
const TURNS_OFF: Both = Both("It turns off soon. Plug it in", "Vai desligar. Ligue na tomada");
const TURN_OFF: Both = Both("Turn off", "Desligar");
const STAY_ON: Both = Both("Stay on", "Ficar ligado");
const BROKE: Both = Both("It had a problem", "Algo deu errado");
const HUNG: Both = Both("It got stuck", "Ele travou");
const LOST_POWER: Both = Both("It lost power", "Ficou sem energia");
const STARTED_AGAIN: Both =
    Both("It started again. The report is on the card", "Ele ligou de novo. O relatório está no cartão");
const NOT_KEPT: Both = Both(
    "It started again. Put a card in to keep the report",
    "Ele ligou de novo. Coloque um cartão para guardar o relatório",
);
const NO_5_V: Both = Both("No 5 V on the pin", "Sem 5 V no pino");
const TOO_MUCH: Both =
    Both("What is plugged in asks for too much. Unplug it", "O que está ligado puxa demais. Desligue-o");
const LATER: Both = Both("9 min more", "Mais 9 min");
const WRONG_VERSION: Both = Both("Wrong version", "Versão errada");
const OTHER_HARDWARE: Both = Both("For other hardware", "Para outro hardware");
const INSTALL_THE_OTHER: Both = Both("Install the one for this device", "Instale a deste aparelho");
const FACTORY_KEYS: Both = Both("Factory keys", "Chaves");
const SOME_MISSING: Both = Both("Some are missing", "Faltam algumas");
const WILL_NOT_WORK: Both =
    Both("The login key and some gates will not work", "A chave de login e alguns portões não vão funcionar");
const SAVED: Both = Both("Saved", "Salvo");
const MY_BIRTHDAY: Both = Both("It is my birthday", "É meu aniversário");
pub(crate) const GOT_IT: Both = Both("Got it", "Entendi");

/// At 10%, once until it was charged again. It is taken back when a cable is in.
pub static BATTERY_LOW: Notice = Notice(Kind::BatteryLow);
/// The gauge asks for it, and it comes with the seconds that are left. A yes turns the device off now, and Right keeps it
/// on for a while. A no only takes this away: whoever let it come turns the device off when the time is over, as without
/// an answer.
pub static BATTERY_EMPTY: Notice = Notice(Kind::BatteryEmpty);
/// The device started again and nobody asked for it: see [`crash`].
pub static CRASH: Notice = Notice(Kind::Crash);
/// A fault turned off the 5 V on the pin, or it did not come on. A yes tries again.
pub static NO_POWER: Notice = Notice(Kind::NoPower);
/// It is about the time that it is for. A no is nine minutes more.
pub static ALARM: Notice = Notice(Kind::Alarm);
/// At every start of a version that was made for other hardware.
pub static OTHER_VERSION: Notice = Notice(Kind::OtherVersion);
/// At every start of a device whose keys from the factory are gone.
pub static NO_KEYS: Notice = Notice(Kind::NoKeys);

/// The first card, remote or gate that was ever saved: see [`crate::gift`]. The number says which.
pub static FIRST: Notice = Notice(Kind::First);
/// Once a year, with how many of them it is.
pub static BIRTHDAY: Notice = Notice(Kind::Birthday);

/// How long the dolphin stays when it comes with something nice, in milliseconds.
const STAYS: u32 = 6_000;

pub struct Notice(Kind);

#[derive(Clone, Copy)]
enum Kind {
    BatteryLow,
    BatteryEmpty,
    Crash,
    NoPower,
    Alarm,
    OtherVersion,
    NoKeys,
    First,
    Birthday,
}

/// Why the device started again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crash {
    Broke,
    Hung,
    LostPower,
}

/// What comes on the first screen after that. `is_kept` is whether the record is on the card.
pub fn crash(why: Crash, is_kept: bool) -> Arrival {
    let why = match why {
        Crash::Broke => 0,
        Crash::Hung => 1,
        Crash::LostPower => 2,
    };
    Arrival::new(&CRASH).with(why * 2 + u32::from(is_kept))
}

impl Guest for Notice {
    fn area(&self) -> &'static str {
        "home"
    }

    fn rank(&self) -> Rank {
        match self.0 {
            Kind::Alarm => Rank::Alarm,
            _ => Rank::Notice,
        }
    }

    fn lasts(&self) -> Option<u32> {
        match self.0 {
            Kind::BatteryEmpty => Some(90_000),
            Kind::Alarm => Some(600_000),
            Kind::First | Kind::Birthday => Some(STAYS),
            _ => None,
        }
    }

    fn left(&self, arrival: &Arrival) -> Option<u32> {
        matches!(self.0, Kind::BatteryEmpty).then(|| arrival.number.saturating_mul(1000))
    }

    fn takes_right(&self) -> bool {
        matches!(self.0, Kind::BatteryEmpty)
    }

    fn signal(&self) -> Signal {
        match self.0 {
            Kind::Alarm => Signal::Alarm,
            Kind::Crash | Kind::NoPower => Signal::Failed,
            Kind::First | Kind::Birthday => Signal::Done,
            _ => Signal::Attention,
        }
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let message = |icon, heading, body| {
            let (heading, body) = (say(heading), say(body));
            Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
        };
        let press = |words| Some(Action::press(say(words)));
        match self.0 {
            Kind::BatteryLow => {
                let action = Some(Action::press(say(common::CLOSE)).harmless());
                let content = message(Icon::Warning, LOW, PLUG_IT_IN);
                to.view("notice.battery.low", &View { action, ..View::new(say(BATTERY), content) });
            }
            Kind::BatteryEmpty => {
                let (heading, body) = (say(EMPTY), say(TURNS_OFF));
                let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: to.left() };
                let action = Some(Action::press(say(TURN_OFF)).commits());
                let right = Some(Action::press(say(STAY_ON)).harmless());
                let view = View::new(say(BATTERY), Content::Message(message));
                to.view("notice.battery.empty", &View { action, right, ..view });
            }
            Kind::Crash => {
                let heading = [BROKE, HUNG, LOST_POWER][(arrival.number / 2).min(2) as usize];
                let is_kept = arrival.number % 2 == 1;
                let content = message(Icon::Warning, heading, if is_kept { STARTED_AGAIN } else { NOT_KEPT });
                let more = is_kept.then(|| say(common::DETAILS));
                to.view(
                    "notice.crash",
                    &View { action: press(common::CLOSE), more, ..View::new("Oxiflipper", content) },
                );
            }
            Kind::NoPower => {
                let content = message(Icon::Warning, NO_5_V, TOO_MUCH);
                to.view("notice.power", &View { action: press(common::TRY_AGAIN), ..View::new("5 V", content) });
            }
            Kind::Alarm => {
                let date = to.known().condition.and_then(|condition| condition.date).map(|date| date.say(language));
                let picture = Picture::Number(arrival.thing.as_str());
                let content = Content::Message(Message { picture, heading: "", body: "", progress: None });
                let title = date.as_ref().map_or("", |date| date.as_str());
                let back = Some(say(LATER));
                to.view("alarm", &View { action: press(common::STOP), back, ..View::new(title, content) });
            }
            Kind::OtherVersion => {
                let content = message(Icon::Warning, OTHER_HARDWARE, INSTALL_THE_OTHER);
                to.view("start.hardware", &View { action: press(GOT_IT), ..View::new(say(WRONG_VERSION), content) });
            }
            Kind::NoKeys => {
                let content = message(Icon::Key, SOME_MISSING, WILL_NOT_WORK);
                to.view("start.keys", &View { action: press(GOT_IT), ..View::new(say(FACTORY_KEYS), content) });
            }
            Kind::First => {
                let first = First::ALL[(arrival.number as usize).min(First::ALL.len() - 1)];
                let (icon, heading, body) = first.says();
                let (heading, body) = (say(heading), say(body));
                let message = Message { picture: Picture::Act(Act::Balances(icon)), heading, body, progress: None };
                let action = Some(Action::press(say(common::CLOSE)).harmless());
                to.view("first", &View { action, ..View::new(say(SAVED), Content::Message(message)) });
            }
            Kind::Birthday => {
                let years = arrival.number;
                let body = match (language, years) {
                    (Language::English, 1) => Line::of("One year with you"),
                    (Language::Portuguese, 1) => Line::of("Um ano com você"),
                    (Language::English, _) => Line::from_format(format_args!("{years} years with you")),
                    (Language::Portuguese, _) => Line::from_format(format_args!("{years} anos com você")),
                };
                let (picture, heading) = (Picture::Act(Act::Celebrates), say(MY_BIRTHDAY));
                let message = Message { picture, heading, body: body.as_str(), progress: None };
                let action = Some(Action::press(say(common::CLOSE)).harmless());
                to.view("birthday", &View { action, ..View::new("Oxiflipper", Content::Message(message)) });
            }
        }
    }

    fn more(&self, arrival: &Arrival) -> Option<Spot> {
        (matches!(self.0, Kind::Crash) && arrival.number % 2 == 1).then(|| Spot::new("home.record"))
    }

    fn scene(&'static self) -> Arrival {
        match self.0 {
            Kind::Crash => crash(Crash::Broke, true),
            Kind::BatteryEmpty => Arrival::new(self).with(60),
            Kind::Birthday => Arrival::new(self).with(1),
            Kind::Alarm => Arrival::new(self).about("07:00").unwrap_or_else(|| Arrival::new(self)),
            _ => Arrival::new(self),
        }
    }
}
