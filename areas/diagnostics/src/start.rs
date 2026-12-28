// SPDX-License-Identifier: GPL-3.0-only

//! The first screen, the lists that only lead on, and the questions before something that costs battery or time.

use oxiflipper_design::{Action, Content, Detail, Icon, List, Name, Row, Text, Touch, View, step};
use oxiflipper_ui::{Around, Both, Change, Ending, Shown, Sight, Stays, settings::TrackMemory, words::common};

use crate::{
    Give, Options, Place, Screen, TITLE, What,
    body::{self, DEVICE},
    health::{Health, PROBLEMS},
    inside::{LOG, MEMORY, TASKS, TRACK},
    page::{MOVED, Page, Then, icon, turned},
    radios::{self, RADIOS},
    samples::{self, SAMPLES},
    usb::USB,
    work::Found,
};

const DEBUG: Both = Both("Debug", "Depuração");
const SLEEP: Both = Both("Sleep", "Sono");
const DEEP: Both = Both("Deep", "Profundo");
const LIGHT: Both = Both("Light", "Leve");
const SIGNALS: Both = Both("Signals", "Sinais");
const ON_PINS: Both = Both("Pins 2, 5", "Pinos 2, 5");
const OFF: Both = Both("Off", "Desligado");
const TURN_ON: Both = Both("Turn on", "Ligar");

/// After the two rows that change something.
const LINKS: [(Both, Place); 8] = [
    (PROBLEMS, Place::Problems),
    (LOG, Place::Log),
    (MEMORY, Place::Memory),
    (TASKS, Place::Tasks),
    (SAMPLES, Place::Samples),
    (DEVICE, Place::Device),
    (RADIOS, Place::Radios),
    (USB, Place::Usb),
];

#[derive(Stays)]
pub(crate) struct Start {
    selected: usize,
    health: Option<Health>,
}

impl Start {
    /// The last one, and only in debug mode.
    const SIGNAL_PINS: usize = 2 + LINKS.len();

    pub fn new(row: usize) -> Self {
        Self { selected: row.min(Self::SIGNAL_PINS), health: None }
    }

    fn rows(is_debug: bool) -> usize {
        Self::SIGNAL_PINS + usize::from(is_debug)
    }
}

impl Page for Start {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let change = Action::press(sight.say(common::CHANGE));
        let system = &sight.settings.system;
        let problems = self.health.map(|health| health.words(sight.language()));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match (at, &problems) {
                (0, _) => Row::new(sight.say(DEBUG), change).detail(Detail::Switch(system.debug)),
                (1, _) => {
                    let now = sight.say(if system.deep_sleep { DEEP } else { LIGHT });
                    Row::new(sight.say(SLEEP), change).detail(Detail::Choice(now.into()))
                }
                (2, Some(count)) => link(sight, PROBLEMS).detail(Detail::News(count.as_str().into())),
                (Self::SIGNAL_PINS, _) => {
                    let now = sight.say(if system.signal_pins { ON_PINS } else { OFF });
                    Row::new(sight.say(SIGNALS), change).detail(Detail::Choice(now.into()))
                }
                _ => link(sight, LINKS[(at - 2).min(LINKS.len() - 1)].0),
            });
        };
        let list = List { count: Self::rows(system.debug), selected: self.selected, row: &row, empty: None };
        to.view("", &View::new(sight.say(TITLE), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        match (self.selected, turned(touch, is_ok)) {
            (0, Some(_)) if !around.settings().system.debug => return Then::To(Place::Debug),
            (0, Some(_)) => around.change_device().system.debug = false,
            (1, Some(_)) if around.settings().system.deep_sleep => return Then::To(Place::Sleep),
            (1, Some(_)) => around.change_device().system.deep_sleep = true,
            (Self::SIGNAL_PINS, Some(_)) => {
                let system = &mut around.change_device().system;
                system.signal_pins = !system.signal_pins;
            }
            (at, _) if is_ok => return Then::To(LINKS[(at - 2).min(LINKS.len() - 1)].1),
            _ => self.selected = step(self.selected, Self::rows(around.settings().system.debug), touch),
        }
        MOVED
    }

    fn what(&self) -> Option<What> {
        Some(What::Health)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::Health(health) = found else { return Change::Stay };
        self.health = Some(health);
        Change::Progress
    }

    /// Nobody asked for that look by opening this, so one that fails is no news.
    fn over(&mut self, _: Ending) -> Change {
        Change::Progress
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

fn link<'a>(sight: &Sight<'a, Options>, words: Both) -> Row<'a> {
    Row::new(sight.say(words), Action::press(sight.say(common::OPEN))).detail(Detail::More)
}

/// A list that only leads on.
#[derive(Stays)]
pub(crate) struct Links {
    list: Lists,
    selected: usize,
}

#[derive(Clone, Copy, Stays)]
pub(crate) enum Lists {
    Device,
    Radios,
    Samples,
}

impl Lists {
    const fn list(self) -> &'static LinkList {
        match self {
            Self::Device => &body::LINKS,
            Self::Radios => &radios::LINKS,
            Self::Samples => &samples::LINKS,
        }
    }
}

pub(crate) struct LinkList {
    /// Its screen.
    pub name: &'static str,
    pub title: Both,
    pub rows: &'static [(Both, Place)],
}

impl Links {
    pub fn new(list: Lists, row: usize) -> Self {
        Self { list, selected: row.min(list.list().rows.len() - 1) }
    }
}

impl Page for Links {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            self.list.list().rows.get(at).into_iter().for_each(|(words, _)| show(link(sight, *words)));
        };
        let list = List { count: self.list.list().rows.len(), selected: self.selected, row: &row, empty: None };
        to.view(self.list.list().name, &View::new(sight.say(self.list.list().title), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if is_ok {
            return Then::To(self.list.list().rows[self.selected].1);
        }
        self.selected = step(self.selected, self.list.list().rows.len(), touch);
        MOVED
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// What the person has to know before they turn something on.
#[derive(Stays)]
pub(crate) struct Warning {
    of: Of,
}

#[derive(Stays)]
enum Of {
    Debug,
    Sleep,
    Track,
    /// Debug mode, for the row with this name.
    Needed(Text<48>),
}

impl Warning {
    pub fn debug() -> Self {
        Self { of: Of::Debug }
    }

    pub fn sleep() -> Self {
        Self { of: Of::Sleep }
    }

    pub fn track() -> Self {
        Self { of: Of::Track }
    }

    pub fn needed(about: &str) -> Self {
        Self { of: Of::Needed(Text::of(about)) }
    }
}

impl Page for Warning {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let (name, title, heading, body, action) = match &self.of {
            Of::Debug => (
                "debug",
                Both("Debug mode", "Modo de depuração"),
                Both("It drains the battery", "Gasta muita bateria"),
                Both("Pins 10 and 12 are for a debugger", "Pinos 10 e 12 para o depurador"),
                TURN_ON,
            ),
            Of::Sleep => (
                "sleep",
                Both("Light sleep", "Sono leve"),
                Both("The battery will not last", "A bateria vai durar pouco"),
                Both("Only if the Flipper freezes", "Use só se o Flipper travar"),
                common::USE,
            ),
            Of::Track => (
                "memory.track",
                TRACK,
                Both("Everything gets slower", "Tudo fica mais lento"),
                Both("Until you turn it off", "Até você desligar"),
                TURN_ON,
            ),
            Of::Needed(name) => {
                let heading = sight.say(Both("Only in debug mode", "Só no modo de depuração"));
                let body = sight.say(Both("It uses more battery", "Ele gasta mais bateria"));
                let title = if name.as_str().is_empty() { sight.say(DEBUG) } else { name.as_str() };
                let content = Content::Message(icon(Icon::Lock, heading, body));
                let action = Some(Action::press(sight.say(TURN_ON)));
                return to.view("needed", &View { action, ..View::new(Name(title), content) });
            }
        };
        let content = Content::Message(icon(Icon::Warning, sight.say(heading), sight.say(body)));
        let action = Some(Action::press(sight.say(action)).commits());
        to.view(name, &View { action, ..View::new(sight.say(title), content) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        if !is_ok {
            return Then::Here(Change::Stay);
        }
        let system = &mut around.change_device().system;
        match self.of {
            Of::Debug => system.debug = true,
            Of::Sleep => system.deep_sleep = false,
            Of::Track => system.track_memory = TrackMemory::Main,
            Of::Needed(_) => return Then::To(Place::Debug),
        }
        Then::Back
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    give("", Place::Start, Screen::Start(Start::new(0)));
    let health = Some(Health { crystal_runs: false, tight: None });
    give("on-a-link", Place::Start, Screen::Start(Start { health, ..Start::new(2) }));
    give("", Place::Debug, Screen::Debug(Warning::debug()));
    give("", Place::Sleep, Screen::Sleep(Warning::sleep()));
    give("", Place::Needed, Screen::Needed(Warning::needed("Pin 10")));
    give("", Place::Track, Screen::Track(Warning::track()));
    give("", Place::Device, Screen::Device(Links::new(Lists::Device, 0)));
    give("", Place::Radios, Screen::Radios(Links::new(Lists::Radios, 0)));
    give("", Place::Samples, Screen::Samples(Links::new(Lists::Samples, 0)));
}
