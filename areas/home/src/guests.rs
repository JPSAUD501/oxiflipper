// SPDX-License-Identifier: GPL-3.0-only

//! What the device itself has to say, over whatever the person sees. Whoever has the battery, the clock and the pins lets
//! each one come, and does what was answered.

use oxiflipper_design::{Action, Content, Drawing, Icon, Line, Message, Picture, Signal, View, drawing};
use oxiflipper_ui::{Arrival, Both, Guest, Language, Rank, Shown, Spot, words::common};

const BATTERY: Both = Both("Battery", "Bateria");
const LOW: Both = Both("Battery low", "Bateria fraca");
const CHARGE_IT: Both = Both("Charge it soon", "Carregue logo");
const EMPTY: Both = Both("Battery empty", "Bateria no fim");
/// The bar counts it. Words that count would take a slow press of OK away each time.
const TURNS_OFF: Both = Both("It turns off in 90 s or less. Charge it", "Desliga em até 90 s. Carregue");
const TURN_OFF: Both = Both("Turn off", "Desligar");
const STAY_ON: Both = Both("Stay on", "Ficar ligado");
const STARTED_AGAIN: Both = Both("The Flipper started again", "O Flipper reiniciou");
const BROKE: Both = Both("Something broke. The report is on the card", "Algo deu errado. O relatório está no cartão");
const HUNG: Both = Both("Something got stuck. The report is on the card", "Algo travou. O relatório está no cartão");
const LOST_POWER: Both =
    Both("The power failed. The report is on the card", "Faltou energia. O relatório está no cartão");
const NOT_KEPT: Both = Both(
    "Something broke. Put a card in to keep the report",
    "Algo deu errado. Coloque um cartão para guardar o relatório",
);
const NO_5_V: Both = Both("The 5 V went off", "O 5 V desligou");
const UNPLUG: Both = Both("Unplug what is on the pins and try again", "Tire o que está nos pinos e repita");
const LATER: Both = Both("Snooze 9 min", "Soneca 9 min");
const WRONG_VERSION: Both = Both("Wrong version", "Versão errada");
const OTHER_HARDWARE: Both = Both("For other hardware", "Para outro hardware");
const INSTALL_THE_OTHER: Both = Both("Install the one for this device", "Instale a deste aparelho");
const FACTORY_KEYS: Both = Both("Factory keys", "Chaves");
const SOME_MISSING: Both = Both("Some are missing", "Faltam algumas");
const WILL_NOT_WORK: Both =
    Both("The login key and some gates will not work", "A chave de login e alguns portões não vão funcionar");
pub(crate) const GOT_IT: Both = Both("Got it", "Entendi");

/// At 10%, once until it was charged again, with the percent that is left. It is taken back when a cable is in.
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

pub struct Notice(Kind);

/// As the one in the line at the top, with what a tenth of it is.
const NEARLY_EMPTY: Drawing = drawing!(
    ".######################.."
    "########################."
    "##....................##."
    "##.###................##."
    "##.###................###"
    "##.###................###"
    "##.###................###"
    "##.###................###"
    "##.###................##."
    "##....................##."
    "########################."
    ".######################.."
);

#[derive(Clone, Copy)]
enum Kind {
    BatteryLow,
    BatteryEmpty,
    Crash,
    NoPower,
    Alarm,
    OtherVersion,
    NoKeys,
}

/// Why the device started again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crash {
    Broke,
    Hung,
    LostPower,
}

fn say_left(language: Language, percent: u32) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{percent}% left")),
        Language::Portuguese if percent == 1 => Line::of("Resta 1%"),
        Language::Portuguese => Line::from_format(format_args!("Restam {percent}%")),
    }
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
                let heading = match arrival.number {
                    0 => Line::of(say(LOW)),
                    percent => say_left(language, percent),
                };
                let (picture, heading, body) = (Picture::Large(&NEARLY_EMPTY), heading.as_str(), say(CHARGE_IT));
                let content = Content::Message(Message { picture, heading, body, progress: None });
                to.view("notice.battery.low", &View { action, ..View::new(say(BATTERY), content) });
            }
            Kind::BatteryEmpty => {
                let (heading, body) = (say(EMPTY), say(TURNS_OFF));
                let message = Message { picture: Picture::Large(&NEARLY_EMPTY), heading, body, progress: to.left() };
                let action = Some(Action::press(say(TURN_OFF)).commits());
                let right = Some(Action::press(say(STAY_ON)).harmless());
                let view = View::new(say(BATTERY), Content::Message(message));
                to.view("notice.battery.empty", &View { action, right, ..view });
            }
            Kind::Crash => {
                let why = [BROKE, HUNG, LOST_POWER][(arrival.number / 2).min(2) as usize];
                let is_kept = arrival.number % 2 == 1;
                let content = message(Icon::Warning, STARTED_AGAIN, if is_kept { why } else { NOT_KEPT });
                let more = is_kept.then(|| say(common::DETAILS));
                to.view(
                    "notice.crash",
                    &View { action: press(common::CLOSE), more, ..View::new("Oxiflipper", content) },
                );
            }
            Kind::NoPower => {
                let content = message(Icon::Warning, NO_5_V, UNPLUG);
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
        }
    }

    fn more(&self, arrival: &Arrival) -> Option<Spot> {
        (matches!(self.0, Kind::Crash) && arrival.number % 2 == 1).then(|| Spot::new("home.record"))
    }

    fn scene(&'static self) -> Arrival {
        match self.0 {
            Kind::Crash => crash(Crash::Broke, true),
            Kind::BatteryLow => Arrival::new(self).with(10),
            Kind::BatteryEmpty => Arrival::new(self).with(60),
            Kind::Alarm => Arrival::new(self).about("07:00").unwrap_or_else(|| Arrival::new(self)),
            _ => Arrival::new(self),
        }
    }
}
