// SPDX-License-Identifier: GPL-3.0-only

//! What the device itself has to say, over whatever the person sees. Whoever has the battery, the clock and the pins lets
//! each one come, and does what was answered.

use oxiflipper_design::{Act, Action, Content, Drawing, Icon, Line, Message, Picture, Signal, View, drawing};
use oxiflipper_ui::{Arrival, Guest, Language, Rank, Shown, Spot};

use crate::{gifts::First, words::*};

/// At 10%, once until it was charged again, with the percent that is left. It is taken back when a cable is in.
pub static BATTERY_LOW: Notice = Notice(Kind::BatteryLow);
/// The gauge asks for it, and it comes with the seconds that are left. A yes turns the device off now, and Right keeps it
/// on for a while. A no only takes this away: whoever let it come turns the device off when the time is over, as without
/// an answer.
pub static BATTERY_EMPTY: Notice = Notice(Kind::BatteryEmpty);
/// The device started again and nobody asked for it: see [`crash`].
pub static CRASH: Notice = Notice(Kind::Crash);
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

    fn cannot_wait(&self) -> bool {
        matches!(self.0, Kind::Alarm | Kind::BatteryEmpty)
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
            Kind::Crash => Signal::Failed,
            Kind::First | Kind::Birthday => Signal::Done,
            _ => Signal::Attention,
        }
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Word| words.of(language);
        let message = |icon, heading, body| {
            let (heading, body) = (say(heading), say(body));
            Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
        };
        let press = |words| Some(Action::press(say(words)));
        match self.0 {
            Kind::BatteryLow => {
                let action = Some(Action::press(say(CLOSE)).harmless());
                let heading = match arrival.number {
                    0 => Line::of(say(LOW)),
                    percent => say_left(language, percent),
                };
                let (picture, heading, body) = (Picture::Large(&NEARLY_EMPTY), heading.as_str(), say(CHARGE_IT));
                let content = Content::Message(Message { picture, heading, body, progress: None });
                to.view("notice.battery.low", &View { action, ..View::new(say(BATTERY), content) });
            }
            Kind::BatteryEmpty => {
                let (heading, body) = (say(BATTERY_IS_EMPTY), say(TURNS_OFF));
                let message = Message { picture: Picture::Large(&NEARLY_EMPTY), heading, body, progress: to.left() };
                let action = Some(Action::press(say(TURN_OFF)).commits());
                let right = Some(Action::press(say(STAY_ON)).harmless());
                let view = View::new(say(BATTERY), Content::Message(message));
                to.view("notice.battery.empty", &View { action, right, ..view });
            }
            Kind::Crash => {
                let why = if arrival.number < 2 { BROKE } else { HUNG };
                let is_kept = arrival.number % 2 == 1;
                let content = message(Icon::Warning, STARTED_AGAIN, if is_kept { why } else { NOT_KEPT });
                let more = is_kept.then(|| say(DETAILS));
                to.view("notice.crash", &View { action: press(CLOSE), more, ..View::new("Oxiflipper", content) });
            }
            Kind::Alarm => {
                let date = to.known().condition.and_then(|condition| condition.date).map(|date| date.say(language));
                let picture = Picture::Number(arrival.thing.as_str());
                let content = Content::Message(Message { picture, heading: "", body: "", progress: None });
                let title = date.as_ref().map_or("", |date| date.as_str());
                let back = Some(say(SNOOZE));
                to.view("alarm", &View { action: press(STOP), back, ..View::new(title, content) });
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
                let action = Some(Action::press(say(CLOSE)).harmless());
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
                let action = Some(Action::press(say(CLOSE)).harmless());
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
            Kind::BatteryLow => Arrival::new(self).with(10),
            Kind::BatteryEmpty => Arrival::new(self).with(60),
            Kind::Birthday => Arrival::new(self).with(1),
            Kind::Alarm => Arrival::new(self).about("07:00").unwrap_or_else(|| Arrival::new(self)),
            _ => Arrival::new(self),
        }
    }
}
