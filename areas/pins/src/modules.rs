// SPDX-License-Identifier: GPL-3.0-only

//! What the modules on the header need to know: where they are, and with which colors the one for a TV draws.

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Detail, Keyboard, List, Row, Text, Touch, Typing, View, step,
};
use oxiflipper_ui::{
    Both, Change, Choice as _, Ending, Nature, Shown, Sight, Stays, Told,
    options::{Rgb, Value as _},
    words::common,
};

use crate::{
    options::{Listen, Options, TvColor, same, turned},
    over::no_power,
    tool::{Near, Tool, Went, change, is_back, is_move, turn},
    words,
    work::{Connected, Does, Expansion, Fault, Found, ModuleEnd, color, hex},
};

const LISTEN_ON: Both = Both("Listen on", "Ouvir em");
const WIFI: Both = Both("Wi-Fi board", "Placa Wi-Fi");
const NRF24: Both = Both("nRF24 radio", "Rádio nRF24");
const RADIO_AND_GPS: Both = same("Sub-GHz, GPS");
const CONNECTED: Both = Both("Connected", "Conectado");
const TV_COLORS: Both = Both("TV colors", "Cores da TV");
const NO_POWER: Both = Both("No 5 V", "Sem 5 V");
const YES: Both = Both("Yes", "Sim");
const NOT_FIRST: Both = Both("No, on 13 and 14", "Não, em 13 e 14");
const NOT_SECOND: Both = Both("No, on 15 and 16", "Não, em 15 e 16");
const OFF: Both = Both("Off", "Desligado");
const DRAWING: Both = Both("Drawing", "Desenho");
const BACKGROUND: Both = Both("Background", "Fundo");
const DRAWING_HEX: Both = Both("Drawing hex", "Desenho hex");
const BACKGROUND_HEX: Both = Both("Backgr. hex", "Fundo hex");
const DRAWING_TITLE: Both = Both("Drawing RRGGBB", "Desenho RRGGBB");
const BACKGROUND_TITLE: Both = Both("Background RRGGBB", "Fundo RRGGBB");
const SPACE: Both = Both("Space", "Espaço");
const ERASE: Both = Both("Delete", "Apagar");
const ERASE_ALL: Both = Both("All", "Tudo");

#[derive(Stays)]
pub(crate) struct Modules {
    page: Page,
    /// There is none until somebody looked.
    pub now: Option<Expansion>,
    is_blind: bool,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard or the name in")]
#[derive(Stays)]
enum Page {
    List {
        selected: usize,
    },
    /// Why the last one that wanted 5 V is not here.
    NoPower(Fault),
    Tv {
        selected: usize,
    },
    Color {
        part: Part,
        keyboard: Keyboard,
    },
}

/// What of a drawing the color is for.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Part {
    Drawing,
    Background,
}

/// The rows of the first list. The radios on the header belong to the area that uses them, and are only there when it is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    Connected,
    Listen,
    Wifi,
    Nrf24,
    Radio,
    Tv,
}

const ROWS: [Shows; 6] = [Shows::Connected, Shows::Listen, Shows::Wifi, Shows::Nrf24, Shows::Radio, Shows::Tv];
const RADIO: &str = "subghz.radio";

fn rows(has_radio: bool) -> impl Iterator<Item = Shows> + Clone {
    ROWS.into_iter().filter(move |row| has_radio || *row != Shows::Radio)
}

impl Modules {
    pub fn new() -> Self {
        Self { page: Page::List { selected: 0 }, now: None, is_blind: false }
    }

    fn typing(part: Part, options: &Options) -> Self {
        let (choice, typed) = match part {
            Part::Drawing => (options.tv_drawing, options.tv_drawing_color),
            Part::Background => (options.tv_background, options.tv_background_color),
        };
        let now = hex(color(choice, typed).unwrap_or(typed));
        let new = || Keyboard::new(Alphabet::Hex, 6).with_lengths(&[6]);
        let keyboard = new().with_text(now.as_str().trim_start_matches('#')).unwrap_or_else(new);
        Self { page: Page::Color { part, keyboard }, ..Self::new() }
    }

    fn show_list(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let options = sight.options;
        let rows = rows(sight.has(RADIO));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = rows.clone().nth(at) else { return };
            let choice = |name: Both, words: Both| {
                Row::new(sight.say(name), change(sight, false)).detail(Detail::Choice(sight.say(words).into()))
            };
            let open =
                |name: Both| Row::new(sight.say(name), Action::press(sight.say(common::OPEN))).detail(Detail::More);
            show(match row {
                Shows::Listen => choice(LISTEN_ON, options.modules_listen.words()),
                Shows::Wifi => choice(WIFI, options.modules_wifi.words()),
                Shows::Nrf24 => choice(NRF24, options.modules_nrf24.words()),
                Shows::Radio => open(RADIO_AND_GPS),
                Shows::Connected if self.fault(options).is_some() => {
                    open(CONNECTED).detail(Detail::News(sight.say(NO_POWER).into()))
                }
                Shows::Connected => {
                    let connected = match (self.now, options.modules_listen) {
                        (_, Listen::Off) => sight.say(OFF),
                        (None, _) => "",
                        (Some(now), _) if now.connected.is_some() => sight.say(YES),
                        (_, Listen::First) => sight.say(NOT_FIRST),
                        (_, Listen::Second) => sight.say(NOT_SECOND),
                    };
                    Row::fact(sight.say(CONNECTED), "").detail(Detail::News(connected.into()))
                }
                Shows::Tv => open(TV_COLORS),
            });
        };
        let list = List { count: rows.clone().count(), selected, row: &row, empty: None };
        to.view("modules", &View::new(sight.say(words::MODULES), Content::List(list)));
    }

    /// Why there is none, when that is the 5 V.
    fn fault(&self, options: &Options) -> Option<Fault> {
        match self.now.filter(|_| options.modules_listen != Listen::Off)? {
            Expansion { connected: None, last_end: Some(ModuleEnd::NoPower(fault)) } => Some(fault),
            _ => None,
        }
    }

    fn show_tv(selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let options = sight.options;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let choice = |name: Both, choice: TvColor, typed: Rgb, show: &mut dyn FnMut(Row<'_>)| {
                let typed = hex(typed);
                let words = if choice == TvColor::Typed { typed.as_str() } else { sight.say(choice.words()) };
                show(Row::new(sight.say(name), change(sight, false)).detail(Detail::Choice(words.into())));
            };
            let open = |name: Both| Row::new(sight.say(name), Action::press(sight.say(common::OPEN)));
            match at {
                0 => choice(DRAWING, options.tv_drawing, options.tv_drawing_color, show),
                1 => choice(BACKGROUND, options.tv_background, options.tv_background_color, show),
                2 => show(open(DRAWING_HEX)),
                _ => show(open(BACKGROUND_HEX)),
            }
        };
        let list = List { count: 4, selected, row: &row, empty: None };
        to.view("modules.tv", &View::new(sight.say(TV_COLORS), Content::List(list)));
    }
}

impl Modules {
    fn at(shows: Shows, has_radio: bool) -> Page {
        Page::List { selected: rows(has_radio).position(|row| row == shows).unwrap_or(0) }
    }

    /// One page up.
    fn up(&mut self, has_radio: bool) -> Went {
        self.page = match &self.page {
            Page::List { .. } => return Went::Back,
            Page::Tv { .. } => Self::at(Shows::Tv, has_radio),
            Page::NoPower(_) => Self::at(Shows::Connected, has_radio),
            Page::Color { part, .. } => Page::Tv { selected: if *part == Part::Drawing { 2 } else { 3 } },
        };
        Change::Returned.into()
    }
}

/// The next color with a name. The typed one is only there by typing it.
fn turned_color(now: TvColor, by: isize) -> TvColor {
    let next = turned(now, by);
    if next == TvColor::Typed { turned(next, by) } else { next }
}

impl Tool for Modules {
    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &self.page {
            Page::List { selected } => self.show_list(*selected, to, sight),
            Page::Tv { selected } => Self::show_tv(*selected, to, sight),
            Page::NoPower(fault) => {
                let view = View::new(sight.say(words::MODULES), no_power(*fault, sight));
                to.view("modules.no-power", &view);
            }
            Page::Color { part, keyboard } => {
                let title = if *part == Part::Drawing { DRAWING_TITLE } else { BACKGROUND_TITLE };
                let words = commands(common::USE, "", sight);
                to.view("modules.tv.color", &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        if let Page::Color { part, keyboard } = &mut self.page {
            let row = if *part == Part::Drawing { 2 } else { 3 };
            match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
                Typing::Going => return Change::Moved.into(),
                Typing::Left => {}
                Typing::Saved => {
                    let typed = Text::<8>::from_format(format_args!("#{}", keyboard.text()));
                    if let Some(color) = Rgb::read(typed.as_str()) {
                        let options = &mut *around.options;
                        let (choice, typed) = match part {
                            Part::Drawing => (&mut options.tv_drawing, &mut options.tv_drawing_color),
                            Part::Background => (&mut options.tv_background, &mut options.tv_background_color),
                        };
                        (*choice, *typed) = (TvColor::Typed, color);
                    }
                }
            }
            self.page = Page::Tv { selected: row };
            return Change::Returned.into();
        }
        if is_back(touch) {
            return self.up(around.has(RADIO));
        }
        let rows = rows(around.has(RADIO));
        let options = &mut *around.options;
        let (selected, count) = match &self.page {
            Page::Tv { selected } => (*selected, 4),
            Page::List { selected } => (*selected, rows.clone().count()),
            Page::NoPower(_) | Page::Color { .. } => return Change::Stay.into(),
        };
        let is_tv = matches!(self.page, Page::Tv { .. });
        if let Some(by) = turn(touch, is_ok) {
            let shows = rows.clone().nth(selected).filter(|_| !is_tv);
            match (shows, selected) {
                (Some(Shows::Listen), _) => options.modules_listen = turned(options.modules_listen, by),
                (Some(Shows::Wifi), _) => options.modules_wifi = turned(options.modules_wifi, by),
                (Some(Shows::Nrf24), _) => options.modules_nrf24 = turned(options.modules_nrf24, by),
                (Some(Shows::Radio), _) if is_ok => return Went::Go(RADIO),
                (Some(Shows::Tv), _) if is_ok => {
                    self.page = Page::Tv { selected: 0 };
                    return Change::Opened.into();
                }
                (Some(Shows::Connected), _) if is_ok => {
                    let Some(fault) = self.fault(options) else { return Change::Stay.into() };
                    self.page = Page::NoPower(fault);
                    return Change::Opened.into();
                }
                (Some(_), _) => return Change::Stay.into(),
                (None, 0) => options.tv_drawing = turned_color(options.tv_drawing, by),
                (None, 1) => options.tv_background = turned_color(options.tv_background, by),
                (None, 2 | 3) if is_ok => {
                    let part = if selected == 2 { Part::Drawing } else { Part::Background };
                    self.page = Self::typing(part, options).page;
                    return Change::Opened.into();
                }
                _ => return Change::Stay.into(),
            }
            return Change::Moved.into();
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        let selected = step(selected, count, touch);
        self.page = if is_tv { Page::Tv { selected } } else { Page::List { selected } };
        Change::Moved.into()
    }

    /// Nothing here goes on but looking for a module, which needs no key to stop it.
    fn stop(&mut self) -> Went {
        self.is_blind = true;
        Change::Returned.into()
    }

    fn does(&self) -> Option<Does> {
        let is_list = matches!(self.page, Page::List { .. });
        (is_list && !self.is_blind).then_some(Does::LookForModules)
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Modules(now)) => self.now = Some(now),
            Told::Over(ending) => self.is_blind = ending != Ending::Done,
            _ => {}
        }
        Change::Stay.into()
    }
}

/// The words of the keys of a keyboard.
pub(crate) fn commands<'a>(save: Both, taken: &'a str, sight: &Sight<'_, Options>) -> Commands<'a> {
    let say = |words| sight.say(words);
    Commands { save: say(save), space: say(SPACE), erase: say(ERASE), all: say(ERASE_ALL), taken }
}

impl Modules {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let options = Options::default();
        let none = Expansion::default();
        let one = Expansion { connected: Some(Connected { speed: 230_400, seconds: 12 }), ..none };
        give("", Self { now: Some(none), ..Self::new() });
        give("connected", Self { now: Some(one), ..Self::new() });
        let fault = Expansion { last_end: Some(ModuleEnd::NoPower(Fault::BatteryLow)), ..none };
        give("no-power", Self { now: Some(fault), ..Self::new() });
        give("", Self { page: Page::NoPower(Fault::BatteryLow), ..Self::new() });
        give("", Self { page: Page::Tv { selected: 0 }, ..Self::new() });
        give("", Self::typing(Part::Drawing, &options));
        give("background", Self::typing(Part::Background, &options));
    }
}
