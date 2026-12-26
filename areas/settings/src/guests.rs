// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself about the settings and the device as a whole: the three things that a program may ask for and
//! never does alone, how an erase of everything went, and what a card brought.

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Name, Question as Asking, Scroll, Signal, Text, View};
use oxiflipper_ports::machine::Trouble;
use oxiflipper_protocol::oxi::{Operation, ProblemCode};
use oxiflipper_ui::{
    Arrival, Both, Everything, Guest, Language, Rank, Shown, Spot,
    options::Kind,
    words::{card, common},
};
use oxiflipper_whole::Wiped;

use crate::{
    rows::{DELETE_ALL, FORMAT, HOME, OFF},
    say::Short,
    show::{Asked, GOT_IT, Notice, all_of_it},
};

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
        let by = arrival.who.as_str();
        match self {
            Self::Card => {
                let words = match arrival.number {
                    0 => Short::default(),
                    kilobytes => all_of_it(kilobytes.into(), language),
                };
                let question = Asked::format(or(card::TITLE.of(language)), words.as_str(), by);
                question.show("card.format.asked", selected, to, language);
            }
            Self::Settings => {
                let words = Both("The SD card stays", "O cartão fica").of(language);
                Asked::reset(or("Flipper"), words, by).show("reset.asked", selected, to, language);
            }
            Self::Everything => {
                let words = Both("The SD card goes too", "O cartão também").of(language);
                Asked::wipe(or("Flipper"), words, by).show("wipe.asked", selected, to, language);
            }
        }
    }

    fn operation(&self) -> Option<Operation> {
        Some(match self {
            Self::Card => Operation::CardFormat,
            Self::Settings => Operation::DeviceReset,
            Self::Everything => Operation::DeviceWipe,
        })
    }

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
        let (icon, notice) = match self {
            Self::Whole => {
                let body = match why {
                    Some(_) => Both("There was no SD card in it", "Não havia cartão SD nele"),
                    None => Both("Nothing was left on the card", "Nada ficou no cartão"),
                };
                let heading = Both("All deleted", "Tudo apagado");
                (Icon::Check, Notice::new("wiped", DELETE_ALL, heading, body).ok(GOT_IT, false))
            }
            Self::NotTheCard => {
                let body = match why {
                    Some(Trouble::OtherCard) => Both("It was another card", "Era outro cartão"),
                    Some(Trouble::InUse) => Both("It was still in use", "Ele ainda estava em uso"),
                    Some(Trouble::Locked) => card::LOCKED,
                    _ => Both("It did not let go of all", "Ele não apagou tudo"),
                };
                let heading = Both("All but the card", "Menos o cartão");
                let notice = Notice::new("wiped.not-the-card", DELETE_ALL, heading, body);
                (Icon::SdCard, notice.ok(FORMAT, false).back(common::CLOSE))
            }
            Self::Halfway => {
                let heading = Both("Not all of it", "Não foi tudo");
                let body = Both("Some may still be there", "Parte ainda pode estar lá");
                let notice = Notice::new("wiped.halfway", DELETE_ALL, heading, body);
                (Icon::Warning, notice.ok(common::TRY_AGAIN, false).back(common::CLOSE))
            }
        };
        notice.show(icon, None, to, language);
    }

    /// The question of the page, so nothing is deleted without another yes.
    fn opens(&self, _: &Arrival) -> Option<Spot> {
        match self {
            Self::Whole => None,
            Self::NotTheCard => Some(Spot::new("settings.card.format")),
            Self::Halfway => Some(Spot::new("settings.wipe")),
        }
    }

    fn scene(&'static self) -> Arrival {
        wiped(match self {
            Self::Whole => Wiped::Whole,
            Self::NotTheCard => Wiped::ButTheCard(Trouble::Locked),
            Self::Halfway => Wiped::Halfway,
        })
    }
}

/// Whether the settings of a card count that only the person may change. The arrival has a line for each, with its name and
/// the value that the card has for it, "lock.usb on", and their number: see [`asks`].
pub static ASKS: Asks = Asks;

pub struct Asks;

/// The question about as many of these, each a name and a value, as there is room for. Its number says how many they are,
/// from the first one on, and a yes is for those.
pub fn asks<'a>(all: impl Iterator<Item = (&'a str, &'a str)>) -> Arrival {
    let mut arrival = Arrival::new(&ASKS);
    for (name, value) in all {
        if arrival.thing.room() < name.len() + value.len() + 2 {
            break;
        }
        for part in [name, " ", value, "\n"] {
            for letter in part.chars() {
                arrival.thing.push(letter);
            }
        }
        arrival.number += 1;
    }
    arrival
}

/// The most that can wait for a yes at once.
const MOST: usize = 8;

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
        Both("In use", "Em uso")
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let what = match (arrival.number, language) {
            (1, _) => Text::of(say(Both("Use the one that came with it?", "Usar o que veio nele?"))),
            (count, Language::English) => Text::from_format(format_args!("Use the {count} that came with it?")),
            (count, Language::Portuguese) => Text::from_format(format_args!("Usar os {count} que vieram nele?")),
        };
        let what: Text<48> = what;
        let answers = [
            Action::press(say(common::NO)),
            Action::press(say(common::DETAILS)),
            Action::press(say(common::USE)).commits(),
        ];
        let thing = Name(what.as_str());
        let question = Asking { icon: Icon::Settings, thing, words: "", by: "", answers: &answers, selected };
        let title = say(Both("Settings on the card", "Ajustes do cartão"));
        to.view("card.asks", &View::new(title, Content::Question(question)));
    }

    fn show_details(
        &self,
        arrival: &Arrival,
        scroll: &Scroll,
        everything: Everything<'_>,
        to: &mut Shown<'_>,
        language: Language,
    ) {
        let mut facts = [Fact::new("", ""); MOST];
        let mut count = 0;
        for (fact, line) in facts.iter_mut().zip(arrival.thing.as_str().lines()) {
            let (name, value) = line.split_once(' ').unwrap_or((line, ""));
            *fact = Fact::new("?", value);
            everything(&mut |group, setting| {
                if name.split_once('.') == Some((group, setting.key)) {
                    *fact = Fact::new(setting.words.of(language), said(setting.kind, value, language));
                }
            });
            count += 1;
        }
        let details = Details { facts: &facts[..count], scroll };
        to.view("card.asks.details", &View::new(common::DETAILS.of(language), Content::Details(details)));
    }

    fn scene(&'static self) -> Arrival {
        let all = [("lock.usb", "on"), ("lock.at_start", "off"), ("look.theme", "Cyberpunk")];
        asks(all.into_iter())
    }
}

/// A value of the card as the page of the setting says it. What the setting cannot be is said as it is.
fn said(kind: Kind, value: &str, language: Language) -> &str {
    let words = match kind {
        Kind::Switch if value == "on" => Some(Both("On", "Ligado")),
        Kind::Switch if value == "off" => Some(OFF),
        Kind::Choice(each) => (0..).map_while(each).find(|(key, _)| *key == value).map(|(_, words)| words),
        Kind::Text { .. } if value.is_empty() => Some(Both("Original", "Original")),
        _ => None,
    };
    words.map_or(value, |words| words.of(language))
}

/// A file of settings could not be read, so it has another name now, and the device goes on with what it has. It is about
/// where the file is.
pub static UNREADABLE: Told = Told::Unreadable;
/// The card did not take a change of the favorites, the menu or the arrows: see [`not_saved`].
pub(crate) static NOT_SAVED: Told = Told::NotSaved;

const NOT_READ: Both = Both("Settings not read", "Ajustes não lidos");

pub enum Told {
    Unreadable,
    NotSaved,
}

/// What to tell when the card refuses a change of what is at hand, which is after the person saw it changed.
pub fn not_saved(why: ProblemCode) -> Arrival {
    Arrival::new(&NOT_SAVED).with(why as u32)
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
                let body = Both("We kept the file", "Guardamos o arquivo");
                let notice = Notice::new("card.unreadable", card::TITLE, NOT_READ, body).ok(GOT_IT, false);
                notice.more(Both("See where", "Ver onde")).show(Icon::File, None, to, language);
            }
            Self::NotSaved => {
                let codes =
                    [ProblemCode::NoCard, ProblemCode::CardUnreadable, ProblemCode::Full, ProblemCode::CardLocked];
                let why = codes.into_iter().find(|code| *code as u32 == arrival.number);
                let body = match why {
                    // The lists have room, so it is the card that has none.
                    Some(ProblemCode::Full) => card::FULL,
                    Some(ProblemCode::NoCard) => card::MISSING,
                    Some(ProblemCode::CardUnreadable) => card::NOT_READ,
                    Some(ProblemCode::CardLocked) => card::LOCKED,
                    _ => common::FAILED,
                };
                let heading = Both("Not saved", "Não salvou");
                let notice = Notice::new("home.refused", HOME, heading, body).ok(GOT_IT, false);
                notice.show(Icon::Warning, None, to, language);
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
        let facts = [Fact::new(Both("Now in", "Agora em").of(language), arrival.thing.as_str())];
        let details = Details { facts: &facts, scroll };
        to.view("card.unreadable.where", &View::new(NOT_READ.of(language), Content::Details(details)));
    }

    fn scene(&'static self) -> Arrival {
        match self {
            Self::Unreadable => {
                let path = "/ext/badusb/.badkb.settings.old1";
                Arrival::new(self).about(path).unwrap_or_else(|| Arrival::new(self))
            }
            Self::NotSaved => not_saved(ProblemCode::CardLocked),
        }
    }
}
