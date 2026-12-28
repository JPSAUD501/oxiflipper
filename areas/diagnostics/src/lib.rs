// SPDX-License-Identifier: GPL-3.0-only

//! What is inside, for whoever works on the device: its log, its memory and its tasks, and a test for each part of it.
//!
//! The screens are in modules by what they are about, and each is a [`Page`]. What they want done is a [`Work`], and
//! [`job::run`] and [`job::run_reach`] do it over the ports, each for the screens of one part of the code.

#![no_std]
#![forbid(unsafe_code)]

mod ask;
mod body;
pub mod card;
mod display;
mod fields;
mod health;
mod infrared;
mod inside;
pub mod job;
mod lines;
mod page;
mod part;
mod radios;
mod samples;
mod start;
pub mod tune;
mod usb;
mod work;

use oxiflipper_design::{Icon, Text, Touch};
use oxiflipper_ports::bench::{self, Refused};
use oxiflipper_protocol::oxi::{Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Area, Around, Both, Card, Change, Door, Entry, Lead, Shown, Sight, Stays, Step, To, Wrong, options,
    options::{Choice, Number},
};

use page::{Page, Then};
use part::{Own, Reach, Scenes};

pub use health::Health;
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
const GOT_IT: Both = Both("Got it", "Entendi");

/// Makes the places of this area, by the part that has the code of each: its name, what it is called as a shortcut, the
/// place it was opened from with its row there, and its screen. A part also has what a program asks for there.
macro_rules! places {
    ($($part:ident $(with $start:ident)? asks $ask:path [$($operation:ident),*] {
        $($place:ident = $name:literal $words:expr, from $parent:ident $row:literal, $page:ident = $make:expr;)*
    })*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub(crate) enum Place {
            Start,
            $($($place,)*)*
        }

        const OPERATIONS: &[Operation] = &[$($(Operation::$operation),*),*];
        const LEADS: &[(Lead, u8)] = &[
            $($((Lead::Entry($name), $part::PART),)*)*
            $($((Lead::Operation(Operation::$operation), $part::PART),)*)*
        ];

        impl Place {
            const ENTRIES: &'static [Entry] = &[$($(Entry { name: $name, words: $words }),*),*];

            const fn part(self) -> u8 {
                match self {
                    Self::Start => Own::PART,
                    $($(Self::$place => $part::PART,)*)*
                }
            }

            fn named(name: &str) -> Option<Self> {
                match name {
                    "" => Some(Self::Start),
                    $($($name => Some(Self::$place),)*)*
                    _ => None,
                }
            }

            /// What its screen is about.
            const fn title(self) -> Both {
                match self {
                    Self::Start => TITLE,
                    $($(Self::$place => $words,)*)*
                }
            }

            /// As others know it.
            const fn whole_name(self) -> &'static str {
                match self {
                    Self::Start => "diagnostics",
                    $($(Self::$place => concat!("diagnostics.", $name),)*)*
                }
            }

            /// Where Back leads, and the row there.
            const fn parent(self) -> (Self, usize) {
                match self {
                    Self::Start => (Self::Start, 0),
                    $($(Self::$place => (Self::$parent, $row),)*)*
                }
            }

            /// Puts its screen in place of this one. It is made where it stays, because the largest take too much of the stack.
            fn opens(self, screen: &mut Screen, row: usize, about: &str, around: &Around<'_, '_, Options>) {
                match self {
                    Self::Start => *screen = Screen::Start(start::Start::new(row)),
                    $($(Self::$place => *screen = Screen::$place(($make)(row, about, around)),)*)*
                }
            }
        }

        #[allow(clippy::large_enum_variant, reason = "there is one, and no heap to put it in")]
        #[derive(Stays)]
        enum Screen {
            Start(start::Start),
            $($($place($page),)*)*
        }

        $(impl Scenes for $part {
            fn page(screen: &Screen) -> Option<&dyn Page> {
                match screen {
                    $(Screen::$start(page) => Some(page),)?
                    $(Screen::$place(page) => Some(page),)*
                    _ => None,
                }
            }

            fn page_mut(screen: &mut Screen) -> Option<&mut dyn Page> {
                match screen {
                    $(Screen::$start(page) => Some(page),)?
                    $(Screen::$place(page) => Some(page),)*
                    _ => None,
                }
            }

            fn ask(
                request: &Request<'_>,
                around: &Around<'_, '_, Options>,
                screen: &mut Screen,
            ) -> Result<(Place, Option<u32>), Wrong> {
                $ask(request, around, screen)
            }
        })*
    };
}

use body::{Battery, Keys, Light, Sound, Vibration};
use display::{Display, Speed};
use fields::{Nfc, Rfid};
use health::Problems;
use infrared::{Pin, Signals};
use inside::{Live, Log, Memory, Registers, Tasks};
use radios::{Bluetooth, Subghz};
use samples::{Pages, Texts};
use start::{Links, Lists, Warning};
use usb::{Slot, SmartCard, Usb};

places! {
    Own with Start asks ask::own [
        RegistersRead, MemoryRead, TasksRead, LogRead, LightSet, VibrationSet, SoundPlay, KeysFollow, DisplayTest
    ] {
        Debug = "debug" Both("Debug mode", "Modo de depuração"), from Start 0, Warning = |_, _, _: &_| Warning::debug();
        Sleep = "sleep" Both("Light sleep", "Sono leve"), from Start 1, Warning = |_, _, _: &_| Warning::sleep();
        Needed = "needed" Both("Only in debug mode", "Só no modo de depuração"), from Start 0,
            Warning = |_, about: &str, _: &_| Warning::needed(about);
        Problems = "problems" health::PROBLEMS, from Start 2, Problems = |_, _, _: &_| Problems::new();
        Log = "log" inside::LOG, from Start 3, Log = |row, _, _: &_| Log::new(row);
        Live = "log.live" inside::SEE_IT, from Log 5, Live = |_, _, _: &_| Live::new();
        Memory = "memory" inside::MEMORY, from Start 4, Memory = |row, _, _: &_| Memory::new(row);
        Track = "memory.track" inside::TRACK, from Memory 5, Warning = |_, _, _: &_| Warning::track();
        Registers = "registers" inside::REGISTERS, from Start 4, Registers = |_, _, _: &_| Registers::new();
        Tasks = "tasks" inside::TASKS, from Start 5, Tasks = |row, _, _: &_| Tasks::new(row);
        Samples = "samples" samples::SAMPLES, from Start 6, Links = |row, _, _: &_| Links::new(Lists::Samples, row);
        Texts = "samples.box" samples::TEXTS, from Samples 0, Texts = |_, _, _: &_| Texts::new();
        Pages = "samples.page" samples::PAGES, from Samples 1, Pages = |_, _, _: &_| Pages::new();
        Device = "device" body::DEVICE, from Start 7, Links = |row, _, _: &_| Links::new(Lists::Device, row);
        Keys = "keys" body::KEYS, from Device 0, Keys = |_, _, _: &_| Keys::new();
        Display = "display" display::DISPLAY, from Device 1,
            Display = |_, _, around: &Around<'_, '_, Options>| Display::new(around.options);
        Speed = "speed" display::SPEED, from Device 2, Speed = |_, _, _: &_| Speed::new();
        Light = "light" body::LIGHT, from Device 3, Light = |row, _, _: &_| Light::new(row);
        Vibration = "vibration" body::VIBRATION, from Device 4, Vibration = |_, _, _: &_| Vibration::new();
        Sound = "sound" body::SOUND, from Device 5, Sound = |row, _, _: &_| Sound::new(row);
        Battery = "battery" body::BATTERY, from Device 6, Battery = |_, _, _: &_| Battery::new();
    }
    Reach asks ask::reach [RadioListen, RadioSend, InfraredTest, FieldSet, UsbLook, UsbSet, CardFollow] {
        Radios = "radios" radios::RADIOS, from Start 8, Links = |row, _, _: &_| Links::new(Lists::Radios, row);
        Subghz = "subghz" radios::SUBGHZ, from Radios 0, Subghz = |row, _, _: &_| Subghz::new(row);
        Bluetooth = "bluetooth" radios::BLUETOOTH, from Radios 1, Bluetooth = |_, _, _: &_| Bluetooth::new();
        Pin = "infrared.pin" infrared::ON_PIN, from Radios 2, Pin = |_, _, _: &_| Pin::new();
        Rfid = "rfid" fields::RFID, from Radios 3, Rfid = |_, _, _: &_| Rfid::new();
        Nfc = "nfc" fields::NFC, from Radios 4, Nfc = |_, _, _: &_| Nfc::new();
        Infrared = "infrared" infrared::SIGNALS, from Radios 5, Signals = |_, _, _: &_| Signals::new();
        Usb = "usb" usb::USB, from Start 9, Usb = |row, _, _: &_| Usb::new(row);
        Card = "usb.card" usb::CARD, from Usb 9, SmartCard = |_, _, _: &_| SmartCard::new(Slot::Empty);
    }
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
    fn what<S: Scenes>(&self) -> Option<What> {
        self.wanted::<S>().filter(|_| !self.is_over && self.problem.is_none())
    }

    fn wanted<S: Scenes>(&self) -> Option<What> {
        S::page(&self.screen)?.what()
    }

    /// Whether OK on a problem looks once more. What a person started is off by then, and only its own key starts it.
    fn can_try_again(&self) -> bool {
        let code = self.problem.as_ref().map(|problem| problem.code);
        self.is_over && !matches!(code, None | Some(ProblemCode::NotFound | ProblemCode::Unsupported))
    }

    /// Lets the page do something, and begins what it wants after that, when that is another thing. A page of the other part
    /// does nothing.
    fn act<S: Scenes, T>(&mut self, nothing: T, act: impl FnOnce(&mut dyn Page) -> T) -> T {
        let before = self.wanted::<S>();
        let Some(page) = S::page_mut(&mut self.screen) else { return nothing };
        let done = act(page);
        if self.is_over && self.wanted::<S>() != before {
            // What a program asked for was over, so its limit is not that of what comes after.
            (self.is_over, self.limit) = (false, None);
        }
        done
    }

    /// Nothing goes on here any more.
    fn rest<S: Scenes>(&mut self) -> Change {
        let before = self.wanted::<S>();
        let change = S::page_mut(&mut self.screen).map_or(Change::Stay, |page| page.stop());
        self.is_over = before.is_some() && self.wanted::<S>() == before;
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
        operations: OPERATIONS,
        guests: &[],
    };
    const PARTS: u8 = part::COUNT;
    const LEADS: &'static [(Lead, u8)] = LEADS;
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        self.place.part()
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        part::door(part)
    }

    /// This and the ones below are for whoever has all of the code.
    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        Self::code(0).open(self, to, around)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        Self::code(self.part()).show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        Self::code(self.part()).touch(self, touch, is_ok, around)
    }

    fn retreat(&mut self, around: &mut Around<'_, '_, Options>) -> bool {
        !matches!(self.back(around), Step::Leave)
    }

    fn is_unsaved(&self) -> bool {
        Self::code(self.part()).is_unsaved(self)
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let mut give = |words, place, screen, problem: Option<Problem>| {
            let is_over = problem.is_some();
            give(words, Self { place, root: place, screen, limit: None, is_over, refused: None, problem });
        };
        let wrong = bench::Wrong { what: Text::of("CC1101 SYNC1"), measured: 0xFF, expected: 0xD3 };
        let problems = [
            ("", ProblemCode::Failed, None),
            ("in-use", ProblemCode::Busy, None),
            ("in-use-by", ProblemCode::Busy, Some(Refused::Busy(Text::of("Infrared")))),
            ("not-here", ProblemCode::NotFound, None),
            ("cannot", ProblemCode::Unsupported, None),
            ("wrong", ProblemCode::Failed, Some(Refused::Wrong(wrong))),
            ("stuck", ProblemCode::Failed, Some(Refused::Stuck)),
        ];
        for (words, code, refused) in problems {
            give(words, Place::Battery, Screen::Battery(Battery::new()), Some(Problem { code, refused }));
        }
        let mut give = |words, place, screen| give(words, place, screen, None);
        start::scenes(&mut give);
        health::scenes(&mut give);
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
