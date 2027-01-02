// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself about the settings and the device as a whole: the three things that a program may ask for and
//! never does alone, how an erase of everything went, and what a card brought.

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Name, Question as Asking, Scroll, Signal, Text, View};
use oxiflipper_ports::machine::Trouble;
use oxiflipper_protocol::oxi::{Operation, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{
    Arrival, Everything, Guest, Language, Note, Now, Posed, Rank, Shown, Sign, Spot, card_code,
    options::{Kind, Setting},
};
use oxiflipper_whole::Wiped;

use crate::{
    always::*,
    asked::{Asked, FORMATS, Over, RESETS, WIPES, all_of_it},
};

/// The same question as the one of the page, with who wants it on it.
pub(crate) struct Erases {
    question: &'static Asked<Always>,
    screen: &'static str,
    /// What goes, where whoever lets this come does not know how it is called. Without words it is the device.
    thing: Option<Always>,
    /// Without any it is how much there is, when the number of the arrival says how many kilobytes that are.
    words: Option<Always>,
    operation: Operation,
}

pub(crate) static CARD_FORMAT: Erases = Erases {
    question: &FORMATS,
    screen: "card.format.asked",
    thing: Some(CARD),
    words: None,
    operation: Operation::CardFormat,
};
pub(crate) static RESET: Erases = Erases {
    question: &RESETS,
    screen: "reset.asked",
    thing: None,
    words: Some(THE_SD_CARD_STAYS),
    operation: Operation::DeviceReset,
};
pub(crate) static WIPE: Erases = Erases {
    question: &WIPES,
    screen: "wipe.asked",
    thing: None,
    words: Some(THE_SD_CARD_GOES_TOO),
    operation: Operation::DeviceWipe,
};

/// The question for the same thing, when who wants it has other words for it than ours: an old message, or a command that
/// was typed. There is none for any other operation, or when the name does not fit.
pub fn question(operation: Operation, by: &str) -> Option<Arrival> {
    let guest = [&CARD_FORMAT, &RESET, &WIPE].into_iter().find(|guest| guest.operation == operation)?;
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
        let size;
        let words = match self.words {
            Some(words) => words.of(language),
            None if arrival.number == 0 => "",
            None => {
                size = all_of_it(arrival.number.into(), language);
                size.as_str()
            }
        };
        let thing = match arrival.thing.as_str() {
            "" => self.thing.map_or("Flipper", |thing| thing.of(language)),
            thing => thing,
        };
        self.question.show(self.screen, &Over { thing, words, by: arrival.who.as_str() }, selected, to, language);
    }

    fn operation(&self) -> Option<Operation> {
        Some(self.operation)
    }
}

impl Posed for Erases {
    fn scene(&'static self) -> Arrival {
        let (thing, number) = if self.thing.is_some() { ("CARTAO", 19_500_000) } else { ("Xamo", 0) };
        let arrival = Arrival::new(self).with(number);
        let named = arrival.clone().from("Claude").and_then(|arrival| arrival.about(thing));
        named.unwrap_or(arrival)
    }
}

/// Something that is only told. The device goes on with what it has.
pub struct Tells {
    note: Note<Always>,
    signal: Signal,
    /// What it says in the place of its usual words when the number of the arrival is one of these.
    reasons: &'static [(u32, Always)],
    /// The screen that OK opens. There the person is asked again before anything is deleted.
    opens: Option<&'static str>,
    /// Under the only row, which is OK, it says where the file is that the arrival is about.
    has_path: bool,
}

const fn failed(note: Note<Always>) -> Tells {
    Tells { note, signal: Signal::Failed, reasons: &[], opens: None, has_path: false }
}

// How an erase of everything went. The device started again since, so it is told over the first screen that there is.
pub(crate) static WIPED: Tells = Tells {
    signal: Signal::Done,
    reasons: &[(Wiped::ButTheCard(Trouble::NoCard).word(), THERE_WAS_NO_CARD)],
    ..failed(Note::new("wiped", Sign::Icon(Icon::Check), DELETE_ALL, ALL_DELETED, NOTHING_WAS_LEFT).ok(GOT_IT))
};
pub(crate) static NOT_THE_CARD: Tells = Tells {
    reasons: &[
        (Wiped::ButTheCard(Trouble::OtherCard).word(), IT_WAS_ANOTHER),
        (Wiped::ButTheCard(Trouble::InUse).word(), IT_WAS_IN_USE),
        (Wiped::ButTheCard(Trouble::Locked).word(), CARD_LOCKED),
    ],
    opens: Some("settings.card.format"),
    ..failed(
        Note::new("wiped.not-the-card", Sign::Icon(Icon::SdCard), DELETE_ALL, ALL_BUT_THE_CARD, DID_NOT_LET_GO)
            .ok(FORMAT)
            .back(CLOSE),
    )
};
pub(crate) static HALF_WIPED: Tells = Tells {
    opens: Some("settings.wipe"),
    ..failed(
        Note::new("wiped.halfway", Sign::Icon(Icon::Warning), DELETE_ALL, NOT_ALL_OF_IT, MAY_STILL_BE_THERE)
            .ok(TRY_AGAIN)
            .back(CLOSE),
    )
};
/// A file of settings could not be read, so it has another name now. It is about where the file is.
pub static UNREADABLE: Tells = Tells {
    has_path: true,
    ..failed(
        Note::new("card.unreadable", Sign::Icon(Icon::File), CARD, SETTINGS_NOT_READ, KEPT_THE_FILE)
            .ok(GOT_IT)
            .more(SEE_WHERE),
    )
};
/// The card did not take a change of the favorites, the menu or the arrows: see [`not_saved`].
pub(crate) static NOT_SAVED: Tells = Tells {
    reasons: &[
        (ProblemCode::NoCard as u32, CARD_MISSING),
        (ProblemCode::CardUnreadable as u32, CARD_NOT_READ),
        // The lists have room, so it is the card that has none.
        (ProblemCode::Full as u32, CARD_FULL),
        (ProblemCode::CardLocked as u32, CARD_LOCKED),
        (ProblemCode::Protected as u32, CARD_LOCKED),
    ],
    ..failed(Note::new("home.refused", Sign::Icon(Icon::Warning), HOME, DID_NOT_SAVE, FAILED).ok(GOT_IT))
};
/// The device could not keep something in its own memory: a setting, the passcode or who paired. What it was makes no
/// difference to what the person can do, so there is one for all.
pub static UNKEPT: Tells = Tells {
    signal: Signal::Attention,
    ..failed(Note::new("unkept", Sign::Icon(Icon::Warning), MEMORY, NOT_KEPT, LAST_CHANGE_IS_LOST).harmless(CLOSE))
};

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

/// What to tell when the card refuses a change of these lists, which is after the person saw it changed. It is with the
/// error of whoever keeps them.
pub fn not_saved(why: Error) -> Arrival {
    Arrival::new(&NOT_SAVED).with(card_code(why) as u32)
}

impl Guest for Tells {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn signal(&self) -> Signal {
        self.signal
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let reason = self.reasons.iter().find(|(number, _)| *number == arrival.number);
        let now = Now { body: reason.map(|(_, words)| words.of(language)), ..Now::default() };
        self.note.show(&now, to, language);
    }

    fn opens(&self, _: &Arrival) -> Option<Spot> {
        self.opens.map(Spot::new)
    }

    fn details(&self) -> Option<usize> {
        self.has_path.then_some(1)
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

impl Posed for Tells {
    fn scene(&'static self) -> Arrival {
        let arrival = Arrival::new(self);
        match self.reasons.last() {
            Some((number, _)) if self.signal == Signal::Failed => arrival.with(*number),
            _ if self.has_path => arrival.clone().about("/ext/badusb/.badkb.settings.old1").unwrap_or(arrival),
            _ => arrival,
        }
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

    fn done(&self, language: Language) -> &'static str {
        IN_USE.of(language)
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
