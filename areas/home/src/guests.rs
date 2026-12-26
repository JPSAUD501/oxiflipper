// SPDX-License-Identifier: GPL-3.0-only

//! What the device itself has to say, over whatever the person sees. Whoever has the battery, the clock and the pins lets
//! each one come, and does what was answered.

use oxiflipper_design::{Action, Content, Icon, Message, Picture, Signal, View};
use oxiflipper_ui::{Arrival, Guest, Language, Rank, Shown, Spot};

use crate::words::*;

/// At 10%, once until it was charged again. It is taken back when a cable is in.
pub static BATTERY_LOW: Notice = Notice(Kind::BatteryLow);
/// The gauge asks for it. A yes turns the device off now. Without an answer it goes off when this is over, and after a no
/// whoever let it come does so at the end of the same time.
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

    fn signal(&self) -> Signal {
        match self.0 {
            Kind::Alarm => Signal::Alarm,
            Kind::Crash | Kind::NoPower => Signal::Failed,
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
                let content = message(Icon::Warning, LOW, PLUG_IT_IN);
                to.view("notice.battery.low", &View { action, ..View::new(say(BATTERY), content) });
            }
            Kind::BatteryEmpty => {
                let content = message(Icon::Warning, BATTERY_IS_EMPTY, TURNS_OFF);
                let action = Some(Action::press(say(TURN_OFF)).commits());
                let back = Some(say(NOT_NOW));
                to.view("notice.battery.empty", &View { action, back, ..View::new(say(BATTERY), content) });
            }
            Kind::Crash => {
                let heading = [BROKE, HUNG, LOST_POWER][(arrival.number / 2).min(2) as usize];
                let is_kept = arrival.number % 2 == 1;
                let content = message(Icon::Warning, heading, if is_kept { STARTED_AGAIN } else { NOT_KEPT });
                let (action, back) = if is_kept { (press(DETAILS), Some(say(CLOSE))) } else { (press(CLOSE), None) };
                to.view("notice.crash", &View { action, back, ..View::new("Oxiflipper", content) });
            }
            Kind::NoPower => {
                let content = message(Icon::Warning, NO_5_V, TOO_MUCH);
                to.view("notice.power", &View { action: press(TRY_AGAIN), ..View::new("5 V", content) });
            }
            Kind::Alarm => {
                let date = to.known().condition.and_then(|condition| condition.date).map(|date| date.say(language));
                let picture = Picture::Number(arrival.thing.as_str());
                let content = Content::Message(Message { picture, heading: "", body: "", progress: None });
                let title = date.as_ref().map_or("", |date| date.as_str());
                let back = Some(say(LATER));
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
        }
    }

    fn opens(&self, arrival: &Arrival) -> Option<Spot> {
        (matches!(self.0, Kind::Crash) && arrival.number % 2 == 1).then(|| Spot::new("home.record"))
    }

    fn scene(&'static self) -> Arrival {
        match self.0 {
            Kind::Crash => crash(Crash::Broke, true),
            Kind::Alarm => Arrival::new(self).about("07:00").unwrap_or_else(|| Arrival::new(self)),
            _ => Arrival::new(self),
        }
    }
}
