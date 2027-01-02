// SPDX-License-Identifier: GPL-3.0-only

//! What the device itself has to say, over whatever the person sees. Whoever has the battery, the clock and the pins lets
//! each one come, and does what was answered.

use oxiflipper_design::{Act, Drawing, Icon, Line, Picture, Signal, drawing};
use oxiflipper_ui::{Arrival, Guest, Language, Now, Posed, Rank, Shown, Sign, Spot};

use crate::{gifts::First, mine::RECORD_PAGE, notes::Note, words::*};

/// At 10%, once until it was charged again, with the percent that is left. It is taken back when a cable is in.
pub static BATTERY_LOW: Notice =
    Notice::new(Kind::BatteryLow, Note::new("notice.battery.low", PLAIN, BATTERY, LOW, CHARGE_IT).harmless(CLOSE));
/// The gauge asks for it, and it comes with the seconds that are left. A yes turns the device off now, and Right keeps it
/// on for a while. A no only takes this away: whoever let it come turns the device off when the time is over, as without
/// an answer.
pub static BATTERY_EMPTY: Notice = Notice {
    lasts: Some(90_000),
    ..Notice::new(
        Kind::BatteryEmpty,
        Note::new("notice.battery.empty", PLAIN, BATTERY, BATTERY_IS_EMPTY, TURNS_OFF).commits(TURN_OFF).right(STAY_ON),
    )
};
/// The device started again and nobody asked for it: see [`crash`].
pub static CRASH: Notice = Notice {
    signal: Signal::Failed,
    ..Notice::new(
        Kind::Crash,
        Note::new("notice.crash", WARNING, OXIFLIPPER, STARTED_AGAIN, BROKE).ok(CLOSE).more(DETAILS),
    )
};
/// It is about the time that it is for. A no is nine minutes more.
pub static ALARM: Notice = Notice {
    signal: Signal::Alarm,
    lasts: Some(600_000),
    ..Notice::new(
        Kind::Alarm,
        Note::new("alarm", PLAIN, NOTHING_MORE, NOTHING_MORE, NOTHING_MORE).ok(STOP).back(SNOOZE),
    )
};
/// At every start of a version that was made for other hardware.
pub static OTHER_VERSION: Notice = Notice::new(
    Kind::OtherVersion,
    Note::new("start.hardware", WARNING, WRONG_VERSION, OTHER_HARDWARE, INSTALL_THE_OTHER).ok(GOT_IT),
);
/// At every start of a device whose keys from the factory are gone.
pub static NO_KEYS: Notice = Notice::new(
    Kind::NoKeys,
    Note::new("start.keys", Sign::Icon(Icon::Key), FACTORY_KEYS, SOME_MISSING, WILL_NOT_WORK).ok(GOT_IT),
);

/// The first card, remote or gate that was ever saved: see [`crate::gift`]. The number says which.
pub static FIRST: Notice = gift(Kind::First, Note::new("first", PLAIN, SAVED, FIRST_CARD_SAVED, UNDER_CARDS));
/// Once a year, with how many of them it is.
pub static BIRTHDAY: Notice =
    gift(Kind::Birthday, Note::new("birthday", Sign::Act(Act::Celebrates), OXIFLIPPER, MY_BIRTHDAY, NOTHING_MORE));

/// Where the notice has a picture of its own.
const PLAIN: Sign = Sign::Dolphin;
const WARNING: Sign = Sign::Icon(Icon::Warning);
/// How long the dolphin stays when it comes with something nice, in milliseconds.
const STAYS: u32 = 6_000;

pub struct Notice {
    kind: Kind,
    note: Note,
    signal: Signal,
    lasts: Option<u32>,
}

impl Notice {
    const fn new(kind: Kind, note: Note) -> Self {
        Self { kind, note, signal: Signal::Attention, lasts: None }
    }
}

const fn gift(kind: Kind, note: Note) -> Notice {
    Notice { signal: Signal::Done, lasts: Some(STAYS), ..Notice::new(kind, note.harmless(CLOSE)) }
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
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

fn say_years(language: Language, years: u32) -> Line {
    match (language, years) {
        (Language::English, 1) => Line::of("One year with you"),
        (Language::Portuguese, 1) => Line::of("Um ano com você"),
        (Language::English, _) => Line::from_format(format_args!("{years} years with you")),
        (Language::Portuguese, _) => Line::from_format(format_args!("{years} anos com você")),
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
        if self.kind == Kind::Alarm { Rank::Alarm } else { Rank::Notice }
    }

    fn lasts(&self) -> Option<u32> {
        self.lasts
    }

    fn cannot_wait(&self) -> bool {
        matches!(self.kind, Kind::Alarm | Kind::BatteryEmpty)
    }

    fn left(&self, arrival: &Arrival) -> Option<u32> {
        self.takes_right().then(|| arrival.number.saturating_mul(1000))
    }

    fn takes_right(&self) -> bool {
        self.kind == Kind::BatteryEmpty
    }

    fn signal(&self) -> Signal {
        self.signal
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>) {
        let voice = to.voice();
        let (mut note, mut now, number) = (self.note, Now::default(), arrival.number);
        let (words, date);
        match self.kind {
            Kind::BatteryLow => {
                now.picture = Some(Picture::Large(&NEARLY_EMPTY));
                if number > 0 {
                    words = say_left(voice.language, number);
                    now.heading = Some(words.as_str());
                }
            }
            Kind::BatteryEmpty => {
                (now.picture, now.progress) = (Some(Picture::Large(&NEARLY_EMPTY)), to.left());
            }
            Kind::Crash if !number.is_multiple_of(2) => {
                now.body = (number > 2).then(|| voice.say(HUNG));
            }
            Kind::Crash => {
                now.body = Some(voice.say(NOT_KEPT));
                note.more = None;
            }
            Kind::Alarm => {
                date = to.known().condition.and_then(|condition| condition.date).map(|date| date.say(voice.language));
                now.title = date.as_ref().map(|date| date.as_str().into());
                now.picture = Some(Picture::Number(arrival.thing.as_str()));
            }
            Kind::First => {
                let (icon, heading, body) = First::ALL[(number as usize).min(First::ALL.len() - 1)].says();
                now.picture = Some(Picture::Act(Act::Balances(icon)));
                (now.heading, now.body) = (Some(voice.say(heading)), Some(voice.say(body)));
            }
            Kind::Birthday => {
                words = say_years(voice.language, number);
                now.body = Some(words.as_str());
            }
            Kind::OtherVersion | Kind::NoKeys => {}
        }
        note.show(&now, to);
    }

    fn more(&self, arrival: &Arrival) -> Option<Spot> {
        (self.kind == Kind::Crash && !arrival.number.is_multiple_of(2)).then(|| Spot::new(RECORD_PAGE))
    }
}

impl Posed for Notice {
    fn scene(&'static self) -> Arrival {
        match self.kind {
            Kind::Crash => crash(Crash::Broke, true),
            Kind::BatteryLow => Arrival::new(self).with(10),
            Kind::BatteryEmpty => Arrival::new(self).with(60),
            Kind::Birthday => Arrival::new(self).with(1),
            Kind::Alarm => Arrival::new(self).about("07:00").unwrap_or_else(|| Arrival::new(self)),
            _ => Arrival::new(self),
        }
    }
}
