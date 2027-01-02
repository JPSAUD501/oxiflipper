// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself about the settings and the device as a whole: the three things that a program may ask for and
//! never does alone, how an erase of everything went, and what a card brought.

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Name, Question as Asking, Scroll, Signal, Text, View};
use oxiflipper_ports::machine::Trouble;
use oxiflipper_protocol::oxi::{Operation, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{
    Arrival, Both, Everything, Guest, Language, Now, Posed, Rank, Shown, Sign, Spot, card_code,
    options::{Kind, Setting},
};
use oxiflipper_whole::Wiped;

use crate::{
    always::*,
    asked::{FORMATS, Over, RESETS, WIPES, all_of_it},
    say::Short,
};

type Notice = oxiflipper_ui::Note<Always>;

/// Each is the same question as the one of the page, with who wants it on it.
pub(crate) enum Erases {
    /// The number of the arrival is how many kilobytes are on it, when that is known.
    Card,
    Settings,
    Everything,
}

pub(crate) static CARD_FORMAT: Erases = Erases::Card;
pub(crate) static RESET: Erases = Erases::Settings;
pub(crate) static WIPE: Erases = Erases::Everything;

/// The question for the same thing, when who wants it has other words for it than ours: an old message, or a command that
/// was typed. There is none for any other operation, or when the name does not fit.
pub fn question(operation: Operation, by: &str) -> Option<Arrival> {
    let guest = [&CARD_FORMAT, &RESET, &WIPE].into_iter().find(|guest| guest.operation() == Some(operation))?;
    Arrival::new(guest).from(by)
}

impl Guest for Erases {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Question
    }

    fn count(&self) -> usize {
        2
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        // Whoever lets it come may not know what it is called.
        let or =
            |without: &'static str| if arrival.thing.as_str().is_empty() { without } else { arrival.thing.as_str() };
        let size = match arrival.number {
            0 => Short::default(),
            kilobytes => all_of_it(kilobytes.into(), language),
        };
        let (question, screen, thing, words) = match self {
            Self::Card => (&FORMATS, "card.format.asked", or(CARD.of(language)), size.as_str()),
            Self::Settings => (&RESETS, "reset.asked", or("Flipper"), THE_SD_CARD_STAYS.of(language)),
            Self::Everything => (&WIPES, "wipe.asked", or("Flipper"), THE_SD_CARD_GOES_TOO.of(language)),
        };
        question.show(screen, &Over { thing, words, by: arrival.who.as_str() }, selected, to, language);
    }

    fn operation(&self) -> Option<Operation> {
        Some(match self {
            Self::Card => Operation::CardFormat,
            Self::Settings => Operation::DeviceReset,
            Self::Everything => Operation::DeviceWipe,
        })
    }
}

impl Posed for Erases {
    fn scene(&'static self) -> Arrival {
        let (thing, number) = match self {
            Self::Card => ("CARTAO", 19_500_000),
            Self::Settings | Self::Everything => ("Xamo", 0),
        };
        let arrival = Arrival::new(self).with(number);
        let named = arrival.clone().from("Claude").and_then(|arrival| arrival.about(thing));
        named.unwrap_or(arrival)
    }
}

/// How an erase of everything went. The device started again since, so it is told over the first screen that there is.
pub(crate) enum Erased {
    Whole,
    NotTheCard,
    Halfway,
}

pub(crate) static WIPED: Erased = Erased::Whole;
pub(crate) static NOT_THE_CARD: Erased = Erased::NotTheCard;
pub(crate) static HALF_WIPED: Erased = Erased::Halfway;

/// What to tell once, after a start that comes after an erase of everything.
pub fn wiped(how: Wiped) -> Arrival {
    let guest = match how {
        // There was nothing else to delete.
        Wiped::Whole | Wiped::ButTheCard(Trouble::NoCard) => &WIPED,
        Wiped::ButTheCard(_) => &NOT_THE_CARD,
        Wiped::Halfway => &HALF_WIPED,
    };
    Arrival::new(guest).with(how.word())
}

impl Guest for Erased {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn signal(&self) -> Signal {
        if let Self::Whole = self { Signal::Done } else { Signal::Failed }
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let why = match Wiped::read(arrival.number) {
            Some(Wiped::ButTheCard(why)) => Some(why),
            _ => None,
        };
        let notice = match self {
            Self::Whole => {
                let body = if why.is_some() { THERE_WAS_NO_CARD } else { NOTHING_WAS_LEFT };
                Notice::new("wiped", Sign::Icon(Icon::Check), DELETE_ALL, ALL_DELETED, body).ok(GOT_IT)
            }
            Self::NotTheCard => {
                let body = match why {
                    Some(Trouble::OtherCard) => IT_WAS_ANOTHER,
                    Some(Trouble::InUse) => IT_WAS_IN_USE,
                    Some(Trouble::Locked) => CARD_LOCKED,
                    _ => DID_NOT_LET_GO,
                };
                let notice =
                    Notice::new("wiped.not-the-card", Sign::Icon(Icon::SdCard), DELETE_ALL, ALL_BUT_THE_CARD, body);
                notice.ok(FORMAT).back(CLOSE)
            }
            Self::Halfway => {
                let notice = Notice::new(
                    "wiped.halfway",
                    Sign::Icon(Icon::Warning),
                    DELETE_ALL,
                    NOT_ALL_OF_IT,
                    MAY_STILL_BE_THERE,
                );
                notice.ok(TRY_AGAIN).back(CLOSE)
            }
        };
        notice.show(&Now::default(), to, language);
    }

    /// The question of the page, so nothing is deleted without another yes.
    fn opens(&self, _: &Arrival) -> Option<Spot> {
        match self {
            Self::Whole => None,
            Self::NotTheCard => Some(Spot::new("settings.card.format")),
            Self::Halfway => Some(Spot::new("settings.wipe")),
        }
    }
}

impl Posed for Erased {
    fn scene(&'static self) -> Arrival {
        wiped(match self {
            Self::Whole => Wiped::Whole,
            Self::NotTheCard => Wiped::ButTheCard(Trouble::Locked),
            Self::Halfway => Wiped::Halfway,
        })
    }
}

/// Whether the settings of a card count that only the person may change: see [`Arrival::add_setting`].
pub static ASKS: Asks = Asks;

pub struct Asks;

impl Guest for Asks {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Question
    }

    /// Nobody waits for the answer. The lock takes it away, and it comes again once the device is open.
    fn lasts(&self) -> Option<u32> {
        None
    }

    fn count(&self) -> usize {
        3
    }

    fn details(&self) -> Option<usize> {
        Some(1)
    }

    fn done(&self) -> Both {
        const { IN_USE.both() }
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Always| words.of(language);
        let what: Text<48> = match (arrival.number, language) {
            (1, _) => Text::of(say(USE_THE_ONE)),
            (count, Language::English) => Text::from_format(format_args!("Use the {count} that came with it?")),
            (count, Language::Portuguese) => Text::from_format(format_args!("Usar os {count} que vieram nele?")),
        };
        let answers = [Action::press(say(NO)), Action::press(say(DETAILS)), Action::press(say(USE)).commits()];
        let thing = Name(what.as_str());
        let question = Asking { icon: Icon::Settings, thing, words: "", by: "", answers: &answers, selected };
        to.view("card.asks", &View::new(say(SETTINGS_ON_CARD), Content::Question(question)));
    }

    fn show_details(
        &self,
        arrival: &Arrival,
        scroll: &Scroll,
        everything: Everything<'_>,
        to: &mut Shown<'_>,
        language: Language,
    ) {
        let mut facts = [Fact::new("", ""); Arrival::MOST_SETTINGS];
        let mut count = 0;
        for (fact, (name, value)) in facts.iter_mut().zip(arrival.settings()) {
            *fact = Fact::new("?", value);
            everything(&mut |group, setting| {
                if name.split_once('.') == Some((group, setting.key)) {
                    *fact = said(setting, value, language);
                }
            });
            count += 1;
        }
        let details = Details { facts: &facts[..count], scroll };
        to.view("card.asks.details", &View::new(DETAILS.of(language), Content::Details(details)));
    }
}

impl Posed for Asks {
    fn scene(&'static self) -> Arrival {
        let mut arrival = Arrival::new(self);
        for (name, value) in [("lock.usb", "on"), ("lock.at_start", "off"), ("look.theme", "Cyberpunk")] {
            arrival.add_setting(name, value);
        }
        arrival
    }
}

/// A value of the card as the page of the setting says it. What the setting cannot be is said as it is.
fn said<'a>(setting: &Setting<'_>, value: &'a str, language: Language) -> Fact<'a> {
    let Some(words) = setting.asks else { return Fact::new("?", value) };
    let value = match setting.kind {
        Kind::Switch if value == "on" => IS_ON.of(language),
        Kind::Switch if value == "off" => OFF.of(language),
        Kind::Text { .. } if value.is_empty() => ORIGINAL.of(language),
        kind => words.value(kind, value, language),
    };
    Fact::new(words.of.of(language), value)
}

/// A file of settings could not be read, so it has another name now, and the device goes on with what it has. It is about
/// where the file is.
pub static UNREADABLE: Told = Told::Unreadable;
/// The card did not take a change of the favorites, the menu or the arrows: see [`not_saved`].
pub(crate) static NOT_SAVED: Told = Told::NotSaved;

pub enum Told {
    Unreadable,
    NotSaved,
}

/// What to tell when the card refuses a change of these lists, which is after the person saw it changed. It is with the
/// error of whoever keeps them.
pub fn not_saved(why: Error) -> Arrival {
    Arrival::new(&NOT_SAVED).with(card_code(why) as u32)
}

impl Guest for Told {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn signal(&self) -> Signal {
        Signal::Failed
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        match self {
            Self::Unreadable => {
                let notice =
                    Notice::new("card.unreadable", Sign::Icon(Icon::File), CARD, SETTINGS_NOT_READ, KEPT_THE_FILE);
                notice.ok(GOT_IT).more(SEE_WHERE).show(&Now::default(), to, language);
            }
            Self::NotSaved => {
                let reasons = [
                    (ProblemCode::NoCard, CARD_MISSING),
                    (ProblemCode::CardUnreadable, CARD_NOT_READ),
                    // The lists have room, so it is the card that has none.
                    (ProblemCode::Full, CARD_FULL),
                    (ProblemCode::CardLocked, CARD_LOCKED),
                    (ProblemCode::Protected, CARD_LOCKED),
                ];
                let why = reasons.into_iter().find(|(code, _)| *code as u32 == arrival.number);
                let body = why.map_or(FAILED, |(_, words)| words);
                let notice =
                    Notice::new("home.refused", Sign::Icon(Icon::Warning), HOME, DID_NOT_SAVE, body).ok(GOT_IT);
                notice.show(&Now::default(), to, language);
            }
        }
    }

    /// Under the only row, which is OK.
    fn details(&self) -> Option<usize> {
        if let Self::Unreadable = self { Some(1) } else { None }
    }

    fn show_details(
        &self,
        arrival: &Arrival,
        scroll: &Scroll,
        _: Everything<'_>,
        to: &mut Shown<'_>,
        language: Language,
    ) {
        let facts = [Fact::new(NOW_IN.of(language), arrival.thing.as_str())];
        let details = Details { facts: &facts, scroll };
        to.view("card.unreadable.where", &View::new(SETTINGS_NOT_READ.of(language), Content::Details(details)));
    }
}

impl Posed for Told {
    fn scene(&'static self) -> Arrival {
        match self {
            Self::Unreadable => {
                let path = "/ext/badusb/.badkb.settings.old1";
                Arrival::new(self).about(path).unwrap_or_else(|| Arrival::new(self))
            }
            Self::NotSaved => not_saved(Error::Protected),
        }
    }
}
