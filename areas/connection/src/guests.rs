// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself when a phone, a computer or a program wants something. Whoever has the links lets each one come,
//! and hears from the shell what the person said: a no ends the pairing or the connection, and does not only close the
//! screen.

use core::ptr;

use oxiflipper_design::{
    Action, Content, Cue, Icon, Label, Message, Name, Picture, Progress, Question, Signal, Text, View,
    system::{Prompt, Who},
};
use oxiflipper_ports::LinkWay;
use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Arrival, Both, Guest, Language, Note, Now, Posed, REFUSED_FOR, Rank, Shown, Sign, Spot};

use crate::always::*;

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
        let (visit, who, number) = match self {
            Self::Code { name, code } => (&CODE, name, code),
            Self::Compare { name, code } => (&COMPARE, name, code),
            Self::Pair { name, digits, is_known: false } => (&PAIR_IT, name, digits),
            Self::Pair { name, digits, is_known: true } => (&PAIR_IT_AGAIN, name, digits),
            Self::Old => (&OLD, "", 0),
            Self::Paired { name } => (&IS_PAIRED, name, 0),
            Self::LetIn { name } => (&LET_IN, name, 0),
            Self::Allowed => (&IS_ALLOWED, "", 0),
            Self::NotPaired => (&DID_NOT_PAIR, "", 0),
            Self::NoRoom => (&FULL, "", 0),
            Self::PairingsLost => (&PAIRINGS_LOST, "", 0),
            Self::Stopped { name } => (&IS_STOPPED, name, REFUSED_FOR / 1000),
            Self::ConnectionLost { name, way } => (&LINK_LOST, name, number(way)),
            Self::Forget { by, .. } => (&FORGETS, by, 0),
            Self::ForgetAll { by, count } => (&FORGETS, by, count),
        };
        let thing = if let Self::Forget { name, .. } = self { name } else { "" };
        Some(Arrival::new(visit).from(who)?.about(thing)?.with(number))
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

/// A screen of [`Coming`].
pub(crate) struct Visit {
    says: What,
    signal: Signal,
    /// In milliseconds, or 0 until somebody read it.
    lasts: u32,
    /// What the number of the arrival is for.
    number: Number,
    /// See [`Guest::pairs`].
    pairs: bool,
}

enum What {
    Tells(Note<Always>),
    /// A question, by its name, about who wants it and what that means.
    Asks(&'static str, By, Always),
    /// The thing that goes, or how many.
    AsksToForget,
}

#[derive(Clone, Copy)]
enum By {
    Device,
    Program,
    Cable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    Nothing,
    /// They are the picture, or in the question.
    Digits,
    /// The seconds that it still stands. What it says is over then.
    Left,
    /// The link that ended, which is the picture.
    Way,
}

const fn tells(signal: Signal, note: Note<Always>) -> Visit {
    Visit { says: What::Tells(note), signal, lasts: 0, number: Number::Nothing, pairs: false }
}

const fn asks(says: What, lasts: u32) -> Visit {
    Visit { says, signal: Signal::Attention, lasts, number: Number::Digits, pairs: false }
}

const CHECK: Sign = Sign::Icon(Icon::Check);
const WARNING: Sign = Sign::Icon(Icon::Warning);
/// The phone gives up then.
const THE_PHONE_WAITS: u32 = 30_000;
const A_MINUTE: u32 = 60_000;

static CODE: Visit = Visit {
    lasts: THE_PHONE_WAITS,
    number: Number::Digits,
    pairs: true,
    ..tells(
        Signal::Attention,
        Note::new("code", Sign::Icon(Icon::Bluetooth), NEW_DEVICE, TYPE_IT, ON_THE_PHONE).back(CANCEL),
    )
};
static COMPARE: Visit = Visit { pairs: true, ..asks(What::Asks("compare", By::Device, SAME_DIGITS), THE_PHONE_WAITS) };
static PAIR_IT: Visit = asks(What::Asks("pair", By::Program, FOR_GOOD), A_MINUTE);
static PAIR_IT_AGAIN: Visit = asks(What::Asks("pair.again", By::Program, IN_ITS_PLACE), A_MINUTE);
static OLD: Visit = asks(What::Asks("old", By::Cable, UNTIL_UNPLUGGED), A_MINUTE);
static IS_PAIRED: Visit =
    Visit { lasts: 1_000, ..tells(Signal::Done, Note::new("done", CHECK, NEW_DEVICE, PAIRED, NOTHING_MORE)) };
static LET_IN: Visit = tells(Signal::Done, Note::new("done.program", CHECK, COMPUTER, PAIRED, HOW_TO_STOP).ok(GOT_IT));
static IS_ALLOWED: Visit =
    Visit { lasts: 1_000, ..tells(Signal::Done, Note::new("done.cable", CHECK, COMPUTER, ALLOWED, NOTHING_MORE)) };
/// What says that it did not work is for the same wait, which goes on.
static DID_NOT_PAIR: Visit = Visit {
    pairs: true,
    ..tells(Signal::Failed, Note::new("failed", WARNING, BLUETOOTH, NOT_PAIRED, TRY_AGAIN_THERE).ok(CLOSE))
};
static FULL: Visit = Visit {
    pairs: true,
    ..tells(Signal::Failed, Note::new("failed.full", WARNING, BLUETOOTH, NO_ROOM, FORGET_ONE).ok(OPEN))
};
static PAIRINGS_LOST: Visit =
    tells(Signal::Failed, Note::new("failed.lost", WARNING, BLUETOOTH, LOST, PAIR_AGAIN).ok(CLOSE));
/// It says when that is over. Whoever wants it gone for good does not have to look for it.
static IS_STOPPED: Visit = Visit {
    lasts: REFUSED_FOR,
    number: Number::Left,
    ..tells(
        Signal::Attention,
        Note::new("stopped", Sign::Icon(Icon::Stop), COMPUTER, STOPPED, NOTHING_MORE).ok(GOT_IT).more(FORGET),
    )
};
static LINK_LOST: Visit = Visit {
    number: Number::Way,
    ..tells(
        Signal::Failed,
        Note::new("acting.lost", Sign::Icon(Icon::Usb), COMPUTER, CONNECTION_LOST, NOTHING_MORE).ok(CLOSE),
    )
};
pub(crate) static FORGETS: Visit = asks(What::AsksToForget, A_MINUTE);

pub(crate) const VISITS: &[&dyn Posed] = &[
    &CODE,
    &COMPARE,
    &PAIR_IT,
    &PAIR_IT_AGAIN,
    &OLD,
    &IS_PAIRED,
    &LET_IN,
    &IS_ALLOWED,
    &DID_NOT_PAIR,
    &FULL,
    &PAIRINGS_LOST,
    &Acting::WAITS,
    &Acting::USES_NFC,
    &IS_STOPPED,
    &LINK_LOST,
    &FORGETS,
];

fn show_forget(arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
    let say = |words: Always| words.of(language);
    let all = paired(arrival.number as usize, [ONE_PAIRED, MANY_PAIRED], language);
    let (title, thing) = match arrival.number {
        0 => (FORGET_IT, name_or(arrival.thing.as_str(), COMPUTER, language)),
        _ => (FORGET_THEM, all.as_str()),
    };
    let answers = [Action::press(say(KEEP)), Action::press(say(FORGET))];
    let by = arrival.who.as_str();
    let question = Question { icon: Icon::Trash, thing: Name(thing), words: "", by, answers: &answers, selected };
    to.view("forget.asked", &View::new(say(title), Content::Question(question)));
}

impl Guest for Visit {
    fn area(&self) -> &'static str {
        crate::NAME
    }

    fn rank(&self) -> Rank {
        if let What::Tells(_) = self.says { Rank::Notice } else { Rank::Question }
    }

    fn lasts(&self) -> Option<u32> {
        Some(self.lasts).filter(|lasts| *lasts > 0)
    }

    fn signal(&self) -> Signal {
        self.signal
    }

    fn counts_down(&self) -> bool {
        self.number == Number::Left
    }

    fn cue(&self) -> Option<Cue> {
        ptr::eq(self, &IS_PAIRED).then_some(Cue::Paired)
    }

    fn count(&self) -> usize {
        if let What::AsksToForget = self.says { 2 } else { 1 }
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language) {
        let say = |words: Always| words.of(language);
        let (who, number) = (arrival.who.as_str(), arrival.number);
        let digits = match self.says {
            What::Asks(_, By::Program, _) => Text::from_format(format_args!("{number:04}")),
            _ => Text::<8>::from_format(format_args!("{:03} {:03}", number / 1000 % 1000, number % 1000)),
        };
        let digits = digits.as_str();
        let note = match &self.says {
            What::Tells(note) => note,
            What::AsksToForget => return show_forget(arrival, selected, to, language),
            What::Asks(screen, by, what) => {
                let (who, yes) = match by {
                    By::Device => {
                        let who = Who::Device { name: name_or(who, NEW_DEVICE, language), digits };
                        (who, Action::press(say(PAIR)).commits())
                    }
                    By::Program => {
                        let who = Who::Program { name: name_or(who, COMPUTER, language), digits };
                        (who, Action::hold(say(ALLOW)))
                    }
                    By::Cable => (Who::Cable(say(BY_CABLE)), Action::press(say(ALLOW)).commits()),
                };
                return to.prompt(screen, &Prompt { who, what: say(*what), no: say(NO), yes });
            }
        };
        // It has the name of whoever it is about, where that is known.
        let mut now = Now { title: (!who.is_empty()).then(|| Name(who).into()), ..Now::default() };
        let again;
        match self.number {
            Number::Nothing => {}
            Number::Digits => now.picture = Some(Picture::Number(digits)),
            Number::Way => now.picture = Some(Picture::Icon(icon(number))),
            Number::Left => {
                again = again_in(number, language);
                now.body = Some(again.as_str());
                now.progress = Some(Progress::Paused((number * 100_000 / REFUSED_FOR).min(100) as u8));
            }
        }
        note.show(&now, to, language);
    }

    fn more(&self, arrival: &Arrival) -> Option<Spot> {
        let about = oxiflipper_design::Line::of(arrival.who.as_str());
        self.counts_down().then(|| Spot::new("connection.forget").about(about))
    }

    fn opens(&self, _: &Arrival) -> Option<Spot> {
        ptr::eq(self, &FULL).then(|| Spot::new(crate::NAME))
    }

    fn is_followed(&self) -> bool {
        self.rank() == Rank::Question
    }

    fn pairs(&self) -> bool {
        self.pairs
    }

    fn operation(&self) -> Option<Operation> {
        matches!(self.says, What::AsksToForget).then_some(Operation::ConnectionForget)
    }
}

impl Posed for Visit {
    fn scene(&'static self) -> Arrival {
        const PHONE: &str = "Pixel da Ana";
        const PROGRAM: &str = "claude-pc";
        let scenes = [
            Coming::Code { name: "", code: 48_213 },
            Coming::Compare { name: PHONE, code: 48_213 },
            Coming::Pair { name: PROGRAM, digits: 4821, is_known: false },
            Coming::Pair { name: PROGRAM, digits: 4821, is_known: true },
            Coming::Paired { name: PHONE },
            Coming::LetIn { name: PROGRAM },
            Coming::Stopped { name: PROGRAM },
            Coming::ConnectionLost { name: PHONE, way: LinkWay::Bluetooth },
            Coming::Forget { by: PROGRAM, name: PHONE },
        ];
        let mut arrivals = scenes.into_iter().filter_map(Coming::arrival);
        arrivals.find(|arrival| ptr::addr_eq(arrival.guest(), self)).unwrap_or_else(|| Arrival::new(self))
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
    pub const WAITS: Self = Self { name: "acting", body: WAITING.both(), comes_in: true, signal: Signal::Working };
    pub const USES_NFC: Self =
        Self { name: "acting.nfc", body: USING_NFC.both(), comes_in: false, signal: Signal::Sending };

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
        to.view(self.name, &View { back: Some(STOP.of(language)), ..View::new(title, content) });
    }
}

impl Posed for Acting {
    fn scene(&'static self) -> Arrival {
        self.arrival("Pixel da Ana", LinkWay::Bluetooth).unwrap_or_else(|| Arrival::new(self))
    }
}
