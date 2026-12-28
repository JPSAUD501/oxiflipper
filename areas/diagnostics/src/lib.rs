// SPDX-License-Identifier: GPL-3.0-only

//! What is inside, for whoever works on the device: its log, its memory and its tasks, and a test for each part of it.
//!
//! The screens are in modules by what they are about, and each is a [`Page`]. What they want done is a [`Work`], and
//! [`job::run`] does it over the ports.

#![no_std]
#![forbid(unsafe_code)]

mod ask;
mod body;
pub mod card;
mod display;
mod fields;
mod infrared;
mod inside;
pub mod job;
mod lines;
mod page;
mod radios;
mod samples;
mod start;
pub mod tune;
mod usb;
mod work;

use oxiflipper_design::{Icon, Key, Signal, Text, Touch, View};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardTrouble, Change, Ending, Entry, Language, Nature, Returned, Says, Shown, Sight,
    Spot, Stays, Step, To, Told, options,
    options::{Choice, Number},
    words::common,
};

use oxiflipper_ports::bench::{Refused, Wrong};
use page::{Page, Then, at_work};

pub use infrared::Held;
pub use work::{Bytes, Exchange, Found, Heard, Lamp, Melody, What, Work};

options! {
    /// Of the display, when the person keeps what they tried.
    pub struct Options on "diagnostics.display" {
        /// The device uses the others from its start. Without it they are what they first were.
        pub keep: bool = false => Both("Keep them", "Manter"),
        pub contrast: Number<0, 63> = Number::near(32) => Both("Contrast", "Contraste"),
        /// Of its resistors, in tenths.
        pub ratio: Number<30, 65, 5> = Number::near(55) => Both("Ratio", "Razão"),
        pub bias: Bias = Bias::Ninth => Both("Bias", "Polarização"),
    }
}

/// Between the voltages of a row that is on and one that is off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Bias {
    Ninth,
    Seventh,
}

impl Choice for Bias {
    const ALL: &'static [Self] = &[Self::Ninth, Self::Seventh];

    fn key(self) -> &'static str {
        match self {
            Self::Ninth => "1_9",
            Self::Seventh => "1_7",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Ninth => Both("1/9", "1/9"),
            Self::Seventh => Both("1/7", "1/7"),
        }
    }
}

const TITLE: Both = Both("Developer", "Técnico");

/// Makes the places of this area: the name of each, what it is called as a shortcut, the place it was opened from with
/// its row there, and its screen.
macro_rules! places {
    ($($place:ident = $name:literal $words:expr, from $parent:ident $row:literal, $page:ident = $make:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub(crate) enum Place {
            Start,
            $($place,)*
        }

        impl Place {
            const ENTRIES: &'static [Entry] = &[$(Entry { name: $name, words: $words }),*];

            fn named(name: &str) -> Option<Self> {
                match name {
                    "" => Some(Self::Start),
                    $($name => Some(Self::$place),)*
                    _ => None,
                }
            }

            /// As others know it.
            const fn whole_name(self) -> &'static str {
                match self {
                    Self::Start => "diagnostics",
                    $(Self::$place => concat!("diagnostics.", $name),)*
                }
            }

            /// Where Back leads, and the row there.
            const fn parent(self) -> (Self, usize) {
                match self {
                    Self::Start => (Self::Start, 0),
                    $(Self::$place => (Self::$parent, $row),)*
                }
            }

            /// Puts its screen in place of this one. It is made where it stays, because the largest take too much of the stack.
            fn opens(self, screen: &mut Screen, row: usize, about: &str, around: &Around<'_, '_, Options>) {
                match self {
                    Self::Start => *screen = Screen::Start(start::Start::new(row)),
                    $(Self::$place => *screen = Screen::$place(($make)(row, about, around)),)*
                }
            }
        }

        #[allow(clippy::large_enum_variant, reason = "there is one, and no heap to put it in")]
        #[derive(Stays)]
        enum Screen {
            Start(start::Start),
            $($place($page),)*
        }

        impl Screen {
            fn page(&self) -> &dyn Page {
                match self {
                    Self::Start(page) => page,
                    $(Self::$place(page) => page,)*
                }
            }

            fn page_mut(&mut self) -> &mut dyn Page {
                match self {
                    Self::Start(page) => page,
                    $(Self::$place(page) => page,)*
                }
            }
        }
    };
}

use body::{Battery, Keys, Light, Sound, Vibration};
use display::{Display, Speed};
use fields::{Nfc, Rfid};
use infrared::{Pin, Signals};
use inside::{Live, Log, Memory, Registers, Tasks};
use radios::{Bluetooth, Subghz};
use samples::{Pages, Texts};
use start::{Links, Lists, Warning};
use usb::{Slot, SmartCard, Usb};

places! {
    Debug = "debug" Both("Debug mode", "Modo de depuração"), from Start 0, Warning = |_, _, _: &_| Warning::debug();
    Sleep = "sleep" Both("Light sleep", "Sono leve"), from Start 1, Warning = |_, _, _: &_| Warning::sleep();
    Needed = "needed" Both("Only in debug mode", "Só no modo de depuração"), from Start 0,
        Warning = |_, about: &str, _: &_| Warning::needed(about);
    Log = "log" inside::LOG, from Start 2, Log = |row, _, _: &_| Log::new(row);
    Live = "log.live" inside::SEE_IT, from Log 5, Live = |_, _, _: &_| Live::new();
    Memory = "memory" inside::MEMORY, from Start 3, Memory = |row, _, _: &_| Memory::new(row);
    Track = "memory.track" inside::TRACK, from Memory 5, Warning = |_, _, _: &_| Warning::track();
    Registers = "registers" inside::REGISTERS, from Start 3, Registers = |_, _, _: &_| Registers::new();
    Tasks = "tasks" inside::TASKS, from Start 4, Tasks = |row, _, _: &_| Tasks::new(row);
    Samples = "samples" samples::SAMPLES, from Start 5, Links = |row, _, _: &_| Links::new(Lists::Samples, row);
    Texts = "samples.box" samples::TEXTS, from Samples 0, Texts = |_, _, _: &_| Texts::new();
    Pages = "samples.page" samples::PAGES, from Samples 1, Pages = |_, _, _: &_| Pages::new();
    Device = "device" body::DEVICE, from Start 6, Links = |row, _, _: &_| Links::new(Lists::Device, row);
    Keys = "keys" body::KEYS, from Device 0, Keys = |_, _, _: &_| Keys::new();
    Display = "display" display::DISPLAY, from Device 1,
        Display = |_, _, around: &Around<'_, '_, Options>| Display::new(around.options);
    Speed = "speed" display::SPEED, from Device 2, Speed = |_, _, _: &_| Speed::new();
    Light = "light" body::LIGHT, from Device 3, Light = |row, _, _: &_| Light::new(row);
    Vibration = "vibration" body::VIBRATION, from Device 4, Vibration = |_, _, _: &_| Vibration::new();
    Sound = "sound" body::SOUND, from Device 5, Sound = |row, _, _: &_| Sound::new(row);
    Battery = "battery" body::BATTERY, from Device 6, Battery = |_, _, _: &_| Battery::new();
    Radios = "radios" radios::RADIOS, from Start 7, Links = |row, _, _: &_| Links::new(Lists::Radios, row);
    Subghz = "subghz" radios::SUBGHZ, from Radios 0, Subghz = |row, _, _: &_| Subghz::new(row);
    Bluetooth = "bluetooth" radios::BLUETOOTH, from Radios 1, Bluetooth = |_, _, _: &_| Bluetooth::new();
    Pin = "infrared.pin" infrared::ON_PIN, from Radios 2, Pin = |_, _, _: &_| Pin::new();
    Rfid = "rfid" fields::RFID, from Radios 3, Rfid = |_, _, _: &_| Rfid::new();
    Nfc = "nfc" fields::NFC, from Radios 4, Nfc = |_, _, _: &_| Nfc::new();
    Infrared = "infrared" infrared::SIGNALS, from Radios 5, Signals = |_, _, _: &_| Signals::new();
    Usb = "usb" usb::USB, from Start 8, Usb = |row, _, _: &_| Usb::new(row);
    Card = "usb.card" usb::CARD, from Usb 8, SmartCard = |_, _, _: &_| SmartCard::new(Slot::Empty);
}

/// Where the person is.
#[derive(Stays)]
pub struct Diagnostics {
    place: Place,
    /// Back leads out of the area from here, because it was opened here.
    root: Place,
    screen: Screen,
    /// What a program asked for ends after so many milliseconds.
    limit: Option<u32>,
    /// What the screen wants was done, so it is not done again.
    is_over: bool,
    /// What a part said about why it does not do it, before that is over.
    refused: Option<Refused>,
    /// Why something did not work, over the screen that wanted it.
    problem: Option<Problem>,
}

/// With what the part itself said, when it was asked.
#[derive(Stays)]
struct Problem {
    code: ProblemCode,
    refused: Option<Refused>,
}

const FAILED: Both = Both("It did not work", "Não funcionou");
const NOT_HERE: Both = Both("Not on this Flipper yet", "Este Flipper ainda não tem isso");
const IN_USE: Both = Both("Something else uses it", "Outra coisa está usando");
const CANNOT: Both = Both("This device cannot do it", "Este aparelho não faz isso");
const NO_ANSWER: Both = Both("It does not answer", "Não responde");
const NO_FIVE_VOLTS: Both = Both("The pins have no 5 V", "Os pinos estão sem 5 V");
const STUCK: Both = Both("It answers, but does not obey", "Responde, mas não obedece");
const WRONG: Both = Both("{} is {}, not {}", "{} é {}, e não {}");
const USED_BY: Both = Both("{} is using it", "{} está usando");
const GOT_IT: Both = Both("Got it", "Entendi");

fn why(problem: &Problem, language: Language) -> Text<64> {
    let words = match &problem.refused {
        Some(Refused::Busy(who)) if !who.as_str().is_empty() => {
            return page::fill(USED_BY.of(language), &[&who.as_str()]);
        }
        Some(Refused::Wrong(Wrong { what, measured, expected })) => {
            let number = |number: &u32| Text::<12>::from_format(format_args!("{number:02X}"));
            let (measured, expected) = (number(measured), number(expected));
            return page::fill(WRONG.of(language), &[&what.as_str(), &measured.as_str(), &expected.as_str()]);
        }
        Some(Refused::NoFiveVolts) => NO_FIVE_VOLTS,
        Some(Refused::Stuck) => STUCK,
        _ => said(problem.code),
    };
    Text::of(words.of(language))
}

fn said(code: ProblemCode) -> Both {
    match code {
        ProblemCode::NotFound => NOT_HERE,
        ProblemCode::Busy => IN_USE,
        ProblemCode::TooManyOpen => common::TOO_MANY,
        ProblemCode::Unsupported => CANNOT,
        _ => NO_ANSWER,
    }
}

impl Default for Diagnostics {
    fn default() -> Self {
        let (place, screen) = (Place::Start, Screen::Start(start::Start::new(0)));
        Self { place, root: place, screen, limit: None, is_over: false, refused: None, problem: None }
    }
}

impl Diagnostics {
    fn go(&mut self, place: Place, row: usize, around: &Around<'_, '_, Options>) {
        place.opens(&mut self.screen, row, "", around);
        (self.place, self.limit, self.is_over) = (place, None, false);
    }

    fn back(&mut self, around: &Around<'_, '_, Options>) -> Step {
        let is_done = around.settings().system.debug;
        let (parent, row) = match (self.place, self.root) {
            (place, root) if place == root => return Step::Leave,
            // Whoever needs debug mode asks for it, and then opens what the person wanted.
            (Place::Debug, Place::Needed) if is_done => return Step::Leave,
            (Place::Debug, Place::Needed) => (Place::Needed, 0),
            (place, _) => place.parent(),
        };
        self.go(parent, row, around);
        Change::Returned.into()
    }

    fn follow(&mut self, then: Then, around: &Around<'_, '_, Options>) -> Step {
        match then {
            Then::Here(change) => change.into(),
            Then::Back => self.back(around),
            Then::To(place) => {
                self.go(place, 0, around);
                Change::Opened.into()
            }
            Then::Use(place) => {
                self.go(place, 0, around);
                if let Screen::Card(card) = &mut self.screen {
                    *card = SmartCard::new(Slot::Card { takes_over: false });
                }
                Change::Opened.into()
            }
            Then::Go(route) => Step::Go(route),
        }
    }

    /// What the page wants, when it was not done yet.
    fn what(&self) -> Option<What> {
        self.screen.page().what().filter(|_| !self.is_over && self.problem.is_none())
    }

    /// Lets the page do something, and begins what it wants after that, when that is another thing.
    fn act<T>(&mut self, act: impl FnOnce(&mut dyn Page) -> T) -> T {
        let before = self.screen.page().what();
        let done = act(self.screen.page_mut());
        if self.is_over && self.screen.page().what() != before {
            // What a program asked for was over, so its limit is not that of what comes after.
            (self.is_over, self.limit) = (false, None);
        }
        done
    }

    /// Nothing goes on here any more.
    fn rest(&mut self) -> Change {
        let before = self.screen.page().what();
        let change = self.screen.page_mut().stop();
        self.is_over = before.is_some() && self.screen.page().what() == before;
        if !self.is_over {
            // What the screen wants now, such as to look again, is no part of what was asked for.
            self.limit = None;
        }
        change
    }
}

impl Area for Diagnostics {
    const CARD: Card = Card {
        name: "diagnostics",
        title: TITLE,
        icon: Icon::Tools,
        is_in_menu: false,
        entries: Place::ENTRIES,
        files: &[],
        operations: ask::OPERATIONS,
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        self.place = Place::named(entry)?;
        self.root = self.place;
        self.place.opens(&mut self.screen, row.unwrap_or(0), about, around);
        Some(())
    }

    fn nature(&self) -> Nature {
        if self.problem.is_some() {
            return at_work(Signal::Failed);
        }
        let nature = self.screen.page().nature();
        // A page may say nothing while a person uses it. What a program began always says so, or Back would not stop it.
        let is_for_program = self.limit.is_some_and(|limit| limit > 0) && self.what().is_some();
        let is_quiet = nature.says == Says::Nothing;
        if is_for_program && is_quiet { Nature { says: Says::Signal(Signal::Waiting), ..nature } } else { nature }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Some(problem) = &self.problem else { return self.screen.page().show(to, sight) };
        let why = why(problem, sight.language());
        let said = page::icon(Icon::Warning, sight.say(FAILED), why.as_str());
        let action = Some(oxiflipper_design::Action::press(sight.say(GOT_IT)));
        let content = oxiflipper_design::Content::Message(said);
        to.view("problem", &View { action, ..View::new(sight.say(TITLE), content) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        if self.problem.is_some() {
            if !is_ok && !is_back {
                return Change::Stay.into();
            }
            self.problem = None;
            // There is nothing to see on a screen that only shows what could not be read.
            return if self.is_over { self.back(around) } else { Change::Returned.into() };
        }
        if is_back && !self.screen.page().takes_back() {
            return self.back(around);
        }
        let then = self.act(|page| page.touch(touch, is_ok, around));
        self.follow(then, around)
    }

    fn end(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let then = self.act(|page| page.end(around));
        self.follow(then, around)
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        self.rest().into()
    }

    fn work(&self) -> Option<Work> {
        let longest = self.limit.or(self.screen.page().longest());
        self.what().map(|what| Work { what, longest })
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if let Told::Over(Ending::Failed(code)) = told
            && let Some(trouble) = CardTrouble::of(code)
        {
            self.rest();
            // What only looks does it again once the card is back.
            self.is_over = false;
            return Step::Card(trouble);
        }
        let change = match told {
            Told::Progress { done, total } => self.act(|page| page.progress(done, total)),
            Told::Found(found) => {
                if let Found::Refused(why) = &found {
                    self.refused = Some(why.clone());
                }
                self.act(|page| page.found(found, around))
            }
            Told::Over(ending) => {
                let refused = self.refused.take();
                let change = self.act(|page| page.over(ending));
                self.rest();
                match ending {
                    Ending::Failed(code) if change == Change::Stay => {
                        self.problem = Some(Problem { code, refused });
                        Change::Opened
                    }
                    _ => change,
                }
            }
        };
        change.into()
    }

    fn stopped(&mut self, _: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
        self.act(|page| page.stopped(done)).into()
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        if let Returned::NotOpened(code) = with {
            self.problem = Some(Problem { code, refused: None });
            // The screen under it is as it was.
            return Change::Opened.into();
        }
        self.act(|page| page.returned(with)).into()
    }

    fn fold(&self) -> Option<Spot> {
        let is_plain = self.place == self.root && self.what().is_none() && self.problem.is_none();
        let spot = Spot::new(self.place.whole_name());
        let spot = match self.screen.page().row() {
            Some(row) => spot.on_row(row),
            None => spot,
        };
        is_plain.then_some(spot)
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        (self.place, self.limit) = ask::open(request, around, &mut self.screen)?;
        self.root = self.place;
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        self.screen.page().told()
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let mut give = |words, place, screen, problem| {
            give(words, Self { place, root: place, screen, limit: None, is_over: false, refused: None, problem });
        };
        let wrong = Wrong { what: Text::of("CC1101 SYNC1"), measured: 0xFF, expected: 0xD3 };
        let problems = [
            ("", ProblemCode::Failed, None),
            ("not-here", ProblemCode::NotFound, None),
            ("in-use", ProblemCode::Busy, Some(Refused::Busy(Text::of("Infrared")))),
            ("wrong", ProblemCode::Failed, Some(Refused::Wrong(wrong))),
            ("stuck", ProblemCode::Failed, Some(Refused::Stuck)),
        ];
        for (words, code, refused) in problems {
            let start = Screen::Start(start::Start::new(0));
            give(words, Place::Start, start, Some(Problem { code, refused }));
        }
        let mut give = |words, place, screen| give(words, place, screen, None);
        start::scenes(&mut give);
        inside::scenes(&mut give);
        samples::scenes(&mut give);
        body::scenes(&mut give);
        display::scenes(&mut give);
        radios::scenes(&mut give);
        infrared::scenes(&mut give);
        fields::scenes(&mut give);
        usb::scenes(&mut give);
    }
}

/// Where a scene goes.
type Give<'g> = dyn FnMut(&'static str, Place, Screen) + 'g;
