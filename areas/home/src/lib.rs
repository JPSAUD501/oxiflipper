// SPDX-License-Identifier: GPL-3.0-only

//! The first screens of the device: the five tabs with the things of the person, the dolphin behind them with its eight
//! arrows, the clock, the passport, and what comes the first time that the device is on.

#![no_std]
#![forbid(unsafe_code)]

mod agent;
mod crashes;
mod dolphin;
mod edit;
mod guests;
mod menu;
mod news;
mod record;
mod rows;
mod start;
mod tabs;
mod work;

use oxiflipper_design::{
    Action, Content, Details, Face, Grown, Icon, Key, Line, Message, Name, Picture, Portrait, Progress, Scroll, Signal,
    Style, Text, Touch, Turn, View, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Action as Does, List, Place, find, label};
use oxiflipper_ui::{
    Area, Around, Arrow, At, Backdrop, Beside, Both, Card, CardProblem, CardTrouble, Change, Dolphin, End, Ending,
    Entry, Language, Mood, Nature, NoOptions, Returned, Route, Says, SdCard, Settings, Shown, Sight, Spot, Step,
    Target, Title, To, Told, Wish,
    settings::OpensOn,
    words::{card, common},
};

use dolphin::Stage;
use edit::{Editor, Page, What};
use record::Record;
use rows::Rows;
use start::Start;
use tabs::Tab;

pub use agent::{Known, Lists, answer, read};
pub use crashes::name_at as crash_name;
pub use guests::{ALARM, BATTERY_EMPTY, BATTERY_LOW, CRASH, Crash, NO_KEYS, NO_POWER, Notice, OTHER_VERSION, crash};
pub use news::{Changed, News};
pub use record::Fact;
pub use work::{Edge, Found, Shelf, Waits, Work, run};

const HOME: Both = Both("Home", "Início");
const DOLPHIN: Both = Both("Dolphin", "Golfinho");
const CLOCK: Both = Both("Clock", "Relógio");
const ALARMS: Both = Both("Alarm", "Alarme");
const NOT_SET: Both = Both("Not set yet", "Ainda sem hora");
const SET_IT: Both = Both("Set it", "Acertar");
const NOT_THERE: Both = Both("It is not there any more", "Não está mais lá");
const MOVED: Both = Both("Moved or deleted", "Mudou ou foi apagado");
const REMOVE: Both = Both("Remove", "Tirar");
const REMOVED: Both = Both("Removed", "Tirado");
const ONLY_THE_ROW: Both = Both("Only off the list", "Só saiu da lista");
const FILES: Both = Both("Files", "Arquivos");
const UNDO: Both = Both("Undo", "Desfazer");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const NOT_MADE: Both = Both("It was not made to open here", "Não foi feito para abrir aqui");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");
const STILL_SAVING: Both = Both("The card is still saving", "O cartão ainda está salvando");
const LIST_CHANGED: Both = Both("The list changed meanwhile", "A lista mudou nesse meio tempo");
const FAVORITES_FULL: Both = Both("Favorites are full", "Favoritos cheios");
const MENU_FULL: Both = Both("The menu is full", "Menu cheio");
const TAKE_ONE_OUT: Both = Both("Take one out first", "Tire um antes");
const CHOOSE: Both = Both("Choose", "Escolher");
const ON_THE_CARD: Both = Both("It is on the card. Put it in", "Ele fica no cartão. Coloque-o");
const SETTINGS: Both = Both("Settings", "Ajustes");
const HOW_IT_GROWS: Both = Both("How it grows", "Como cresce");
/// The same beside a key, where upright there is less room.
const GROWTH: Both = Both("Growth", "Como cresce");
/// What [`Deed`](oxiflipper_ui::Deed) says that each thing is worth, for who does not want a table.
const GROWS: Both = Both(
    "Save something: 3 points.\nRead a card or learn a remote: 3.\nUse what you saved: 1 or 2.\nLook around or listen: \
     1.\nEach kind has a limit for a day.",
    "Salvar algo: 3 pontos.\nLer um cartão ou aprender um controle: 3.\nUsar o que você salvou: 1 ou 2.\nOlhar ou \
     ouvir: 1.\nCada tipo tem um limite por dia.",
);
const LAST_LEVEL: Both = Both("The last level", "O último nível");
const NEW_LEVEL: Both = Both("A new level", "Nível novo");
const GO_UP: Both = Both("Go up", "Subir");

/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;
/// How long it can be taken back that something left a list, in milliseconds.
const CAN_UNDO: u32 = 4_000;

const ALARM_PAGE: &str = "settings.alarms";
const CLOCK_PAGE: &str = "settings.clock";
const CARD_PAGE: &str = "settings.card";
const DOLPHIN_PAGE: &str = "settings.dolphin";
const TURN_OFF_PAGE: &str = "settings.battery.off";

pub struct Home {
    screen: Screen,
    tab: Tab,
    /// Of each tab, so that each is as the person left it.
    selected: [usize; Tab::ALL.len()],
    /// Of the tab that is on.
    rows: Rows,
    record: Record,
    /// What was read or heard and is not saved yet.
    waits: Waits,
    /// Where the person is on the pages that put these lists together.
    editor: Editor,
    /// What the person opened from here, until it is known whether it opened.
    led: Option<Target>,
    stage: Stage,
    /// The selected place of the menu, for who does not have the tabs.
    on_menu: usize,
    /// Where the tab was opened, when that is not the way that the tabs have by themselves.
    tabs_from: Option<Under>,
    /// How the device was held when something was last done here.
    turn: Turn,
}

impl Default for Home {
    fn default() -> Self {
        Self::on(Screen::First)
    }
}

/// Where a screen was opened, and where Back goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Under {
    Tabs,
    Dolphin,
    Editor,
    Menu(Style),
}

#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the path in")]
enum Screen {
    /// The one that the person chose, which is known once the settings are back.
    First,
    Tabs,
    Dolphin,
    /// In the place of the tabs, for who wants it so.
    Menu {
        style: Style,
    },
    /// What the arrows open there, once.
    Arrows {
        selected: usize,
    },
    Clock {
        from: Under,
    },
    Passport {
        from: Under,
    },
    /// What makes it go up, and all the points that it has.
    Grows {
        from: Under,
        scroll: Scroll,
    },
    Level {
        from: Under,
    },
    Gone {
        from: Under,
        list: List,
        target: Target,
    },
    Edit(Page),
    Removed {
        from: Under,
        list: List,
        target: Target,
        row: usize,
    },
    Problem {
        from: Under,
        /// What did not open, by its name. It is ours for a place.
        target: Target,
        why: Why,
    },
    Start(Start),
    /// What is known of the problem that made the device start again.
    Record {
        is_read: bool,
        scroll: Scroll,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    TooMany,
    NotHere,
    /// The list could not be changed.
    NotSaved(ProblemCode, Again),
    /// The list that is being put together.
    Full,
}

/// What did not reach a list, to do it once more.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Again {
    Removes { list: List },
    PutsBack { list: List, row: usize },
    Takes,
    Drops { from: usize, at: usize },
    Resets,
}

impl Home {
    fn on(screen: Screen) -> Self {
        Self {
            screen,
            tab: Tab::Favorites,
            selected: [0; Tab::ALL.len()],
            rows: Rows::default(),
            record: Record::default(),
            waits: Waits::default(),
            editor: Editor::FIRST,
            led: None,
            stage: Stage::new(),
            on_menu: 0,
            tabs_from: None,
            turn: Turn::Landscape,
        }
    }

    fn at(tab: Tab, row: usize) -> Self {
        let mut home = Self { tab, ..Self::on(Screen::Tabs) };
        home.selected[tab as usize] = row;
        home
    }

    const fn under(&self) -> Under {
        match self.screen {
            Screen::Dolphin | Screen::Arrows { .. } => Under::Dolphin,
            Screen::Edit(_) => Under::Editor,
            Screen::Menu { style } => Under::Menu(style),
            Screen::Problem { from, .. } | Screen::Gone { from, .. } | Screen::Removed { from, .. } => from,
            _ => Under::Tabs,
        }
    }

    fn go_to(&mut self, tab: Tab) {
        self.hold_rows(tab);
        self.screen = Screen::Tabs;
    }

    /// Those of another tab are not known yet.
    fn hold_rows(&mut self, tab: Tab) {
        if self.tab != tab {
            (self.tab, self.rows) = (tab, Rows::default());
        }
    }

    fn goes(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    fn back_to(&mut self, from: Under) -> Step {
        match from {
            Under::Tabs => self.screen = Screen::Tabs,
            Under::Dolphin => self.screen = Screen::Dolphin,
            Under::Editor => self.screen = Screen::Edit(Page::Rows),
            Under::Menu(style) => self.open_menu(style),
        }
        Change::Returned.into()
    }

    /// To the end of the way. The first time it says what is new there.
    fn end_of_way(&mut self, around: &Around<'_, '_, NoOptions>) {
        self.screen =
            if around.settings().home.knows_arrows { Screen::Dolphin } else { Screen::Arrows { selected: 0 } };
    }

    /// As far as anyone knows. Until the card says so, there may be some.
    fn has_no_favorite(&self, around: &mut Around<'_, '_, NoOptions>) -> bool {
        if matches!(around.card(), Some(SdCard::Missing | SdCard::Bad(_))) {
            return !tabs::keeps_some(around);
        }
        let favorites = around.favorites();
        let is_empty = self.tab == Tab::Favorites && self.rows.count == Some(0);
        is_empty || favorites.is_there() && favorites.count() == 0
    }

    /// The tab that home opens on, and where Back goes from the others. While there is no favorite, what can be read is
    /// of more use than a list with nothing in it.
    fn first_tab(&self, around: &mut Around<'_, '_, NoOptions>) -> Tab {
        if self.has_no_favorite(around) { Tab::Read } else { Tab::Favorites }
    }

    /// The first screen, once it is known which one that is, and what goes by the settings on any of them.
    fn begin(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if matches!(self.screen, Screen::First) {
            if begins_with_dolphin(around.settings()) {
                self.end_of_way(around);
            } else if self.has_no_favorite(around) {
                self.go_to(Tab::Read);
            } else if around.favorites().is_there() {
                self.screen = Screen::Tabs;
            }
        }
        self.turn = around.settings().turn;
        self.stage.follow(around);
    }

    fn fail(&mut self, target: Target, why: Why) -> Step {
        let from = self.under();
        self.goes(Screen::Problem { from, target, why })
    }

    /// The list could not be changed.
    fn not_saved(
        &mut self,
        target: Target,
        code: ProblemCode,
        again: Again,
        around: &Around<'_, '_, NoOptions>,
    ) -> Step {
        match CardTrouble::of(code) {
            Some(trouble) => trouble_with(&target, trouble, around.settings().language),
            None => self.fail(target, Why::NotSaved(code, again)),
        }
    }

    fn does_again(&mut self, target: Target, again: Again, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let under = self.under();
        match again {
            Again::Removes { list } => self.remove(under, list, target, around),
            Again::PutsBack { list, row } => self.put_back(under, list, target, row, around),
            Again::Takes => self.takes(Some(target), around),
            Again::Drops { from, at } => self.drops(&target, from, at, around),
            Again::Resets => self.resets(around),
        }
    }

    /// Opens what a favorite, a row of the menu or an arrow leads to.
    fn lead(&mut self, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_out = around.card() == Some(SdCard::Missing);
        let route = match target {
            Target::Action(name) => return self.act(name.as_str(), target, around),
            Target::Place(name) => match (Tab::find(name.as_str()), find(name.as_str())) {
                (Some(tab), _) => {
                    match self.under() {
                        Under::Tabs | Under::Editor => {}
                        Under::Dolphin => self.tabs_from = None,
                        from @ Under::Menu(_) => self.tabs_from = Some(from),
                    }
                    self.go_to(tab);
                    return Change::Opened.into();
                }
                (None, Some(place)) if around.has(place.screen) => Route::to(place.screen),
                _ => return self.fail(target.clone(), Why::NotHere),
            },
            _ if is_out => return trouble_with(target, CardProblem::Unusable.into(), around.settings().language),
            Target::Thing(path) | Target::File(path) => Route::File(path.clone()),
            Target::Folder(path) => Route::Spot(Spot::new("files").about(path.clone())),
            Target::Mod(name) => Route::Spot(Spot::new("mods.open").about(Line::of(name.as_str()))),
        };
        self.led = Some(target.clone());
        Step::Go(route)
    }

    fn act(&mut self, name: &str, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let from = self.under();
        let page = match Does::find(name) {
            None => return self.fail(target.clone(), Why::NotHere),
            Some(Does::Clock) => return self.goes(Screen::Clock { from }),
            Some(Does::Dolphin) => return self.goes(Screen::Passport { from }),
            Some(Does::DarkDisplay) => {
                let display = &mut around.change_device().display;
                display.dark = !display.dark;
                return Change::Moved.into();
            }
            Some(does @ (Does::ThisFlipper | Does::TurnOff | Does::DeleteAll)) => page_of(does).unwrap_or_default(),
            Some(does @ (Does::Shortcuts | Does::Lock | Does::LockKeys | Does::LockAndTurnOff)) => {
                around.asks(match does {
                    Does::Shortcuts => Wish::Panel,
                    Does::Lock => Wish::Lock,
                    Does::LockAndTurnOff => Wish::LockAndTurnOff,
                    _ => Wish::LockKeys,
                });
                return Change::Stay.into();
            }
        };
        if around.has(page) {
            self.led = Some(target.clone());
            Step::Go(Route::to(page))
        } else {
            self.fail(target.clone(), Why::NotHere)
        }
    }

    fn touch_dolphin(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (key, is_held) = match touch {
            Touch::Press(Key::Ok) => {
                match menu::style(around.settings().look.menu) {
                    Some(style) => self.open_menu(style),
                    None => (self.screen, self.tabs_from) = (Screen::Tabs, None),
                }
                return Change::Opened.into();
            }
            Touch::Hold(Key::Ok) => {
                self.stage.wants_another();
                return Change::Stay.into();
            }
            Touch::Press(key) => (key, false),
            Touch::Hold(key) => (key, true),
            Touch::Repeat(_) | Touch::Release(_) => return Change::Stay.into(),
        };
        self.stage.press();
        // The dolphin says so on the screen.
        if (key, is_held) == (Key::Right, false) {
            if around.home().dolphin.go_up() {
                return self.goes(Screen::Level { from: Under::Dolphin });
            }
            if let Some(page) = self.stage.leads().filter(|page| around.has(page)) {
                self.led = find(page).map(Place::target);
                return Step::Go(Route::to(page));
            }
        }
        match around.home().arrows.get(Arrow { key, is_held }).cloned() {
            Some(target) => self.lead(&target, around),
            None => Change::Stay.into(),
        }
    }

    fn remove(&mut self, from: Under, list: List, target: Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let removed = Self::list_of(list, around).remove(&target);
        self.rows.read_again();
        match removed {
            Ok(Some(row)) => self.goes(Screen::Removed { from, list, target, row }),
            Ok(None) => self.back_to(from),
            Err(code) => self.not_saved(target, code, Again::Removes { list }, around),
        }
    }

    fn put_back(
        &mut self,
        from: Under,
        list: List,
        target: Target,
        row: usize,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Step {
        let added = Self::list_of(list, around).add(target.clone(), Some(row));
        self.rows.read_again();
        match added {
            Ok(_) => self.back_to(from),
            Err(code) => self.not_saved(target, code, Again::PutsBack { list, row }, around),
        }
    }

    fn show_clock(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let action = |words, page| sight.has(page).then(|| Action::press(sight.say(words)));
        let Some(condition) = sight.condition().filter(|condition| !condition.time.as_str().is_empty()) else {
            let message =
                Message { picture: Picture::Icon(Icon::Clock), heading: sight.say(NOT_SET), body: "", progress: None };
            let view = View::new(sight.say(CLOCK), Content::Message(message));
            return to.view("clock", &View { action: action(SET_IT, CLOCK_PAGE), ..view });
        };
        let date = condition.date.map(|date| date.say(sight.language()));
        let heading = date.as_ref().map_or("", |date| date.as_str());
        let picture = Picture::Number(condition.time.as_str());
        let message = Message { picture, heading, body: condition.half(), progress: None };
        let view = View::new(sight.say(CLOCK), Content::Message(message));
        to.view("clock", &View { action: action(ALARMS, ALARM_PAGE), ..view });
    }

    fn show_passport(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let dolphin = &sight.home().dolphin;
        let language = sight.language();
        let level = say_level(language, dolphin.level());
        let is_ready = dolphin.is_ready();
        let (body, percent) = match dolphin.progress() {
            None => (Line::of(sight.say(LAST_LEVEL)), None),
            Some((now, all)) => (say_points(language, dolphin.mood(), now, all), Some((now * 100 / all.max(1)) as u8)),
        };
        let is_out = sight.card() == Some(SdCard::Missing);
        let message = Message {
            picture: Picture::Portrait(portrait(dolphin)),
            heading: if is_ready { sight.say(NEW_LEVEL) } else { level.as_str() },
            body: if is_out { sight.say(card::MISSING) } else { body.as_str() },
            progress: percent.filter(|_| !is_out).map(Progress::Known),
        };
        let name = sight.condition().map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let does = if is_ready { GO_UP } else { GROWTH };
        let more = sight.has(DOLPHIN_PAGE).then(|| sight.say(SETTINGS));
        let view = View::new(Name(name.unwrap_or("Oxiflipper")), Content::Message(message));
        to.view("passport", &View { action: Some(Action::press(sight.say(does))), more, ..view });
    }

    fn show_problem(&self, target: &Target, why: Why, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (heading, body, does) = match why {
            Why::TooMany => (DOES_NOT_OPEN, common::TOO_MANY, None),
            Why::NotHere => (DOES_NOT_OPEN, NOT_MADE, None),
            Why::NotSaved(ProblemCode::Busy, _) => (NOT_SAVED, STILL_SAVING, Some(common::TRY_AGAIN)),
            Why::NotSaved(..) => (NOT_SAVED, LIST_CHANGED, Some(common::TRY_AGAIN)),
            Why::Full if self.editor.what == What::List(List::Menu) => (MENU_FULL, TAKE_ONE_OUT, Some(CHOOSE)),
            Why::Full => (FAVORITES_FULL, TAKE_ONE_OUT, Some(CHOOSE)),
        };
        let (heading, body) = (sight.say(heading), sight.say(body));
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let action = does.map(|words| Action::press(sight.say(words)));
        to.view("problem", &View { action, ..View::new(label(target, sight.language()), Content::Message(message)) });
    }
}

/// Where a file or a folder was. Most of the time it was moved, and is not far.
fn folder_of(target: &Target) -> Option<Line> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target else { return None };
    path.as_str().rsplit_once('/').map(|(folder, _)| Line::of(folder))
}

/// The page that an action opens, which this device may not have.
const fn page_of(does: Does) -> Option<&'static str> {
    match does {
        Does::ThisFlipper => Some("settings.about"),
        Does::TurnOff => Some(TURN_OFF_PAGE),
        Does::DeleteAll => Some("settings.wipe"),
        Does::Shortcuts
        | Does::Lock
        | Does::LockKeys
        | Does::LockAndTurnOff
        | Does::Clock
        | Does::Dolphin
        | Does::DarkDisplay => None,
    }
}

/// The thing is there, and the card that has it is not. The person is where they were once it is back.
fn trouble_with(target: &Target, trouble: CardTrouble, language: Language) -> Step {
    let name = Line::of(label(target, language).text());
    Step::Card(trouble.titled(Title::Theirs(name)).saying(ON_THE_CARD))
}

fn say_level(language: Language, level: u8) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Level {level}")),
        Language::Portuguese => Line::from_format(format_args!("Nível {level}")),
    }
}

fn say_all(language: Language, points: u32) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{points} points in all")),
        Language::Portuguese => Line::from_format(format_args!("{points} pontos ao todo")),
    }
}

/// It grows up in three pictures, ten levels for each, and the face is its mood.
fn portrait(dolphin: &Dolphin) -> Portrait {
    let grown = match dolphin.level() {
        0..=10 => Grown::Calf,
        11..=20 => Grown::Adult,
        _ => Grown::Old,
    };
    let face = match dolphin.mood() {
        Mood::Happy => Face::Happy,
        Mood::Calm => Face::Calm,
        Mood::Angry => Face::Angry,
    };
    Portrait { grown, face }
}

fn say_points(language: Language, mood: Mood, now: u32, all: u32) -> Line {
    match (language, mood) {
        (Language::English, Mood::Happy) => Line::from_format(format_args!("Happy. {now} of {all} points")),
        (Language::English, Mood::Calm) => Line::from_format(format_args!("Calm. {now} of {all} points")),
        (Language::English, Mood::Angry) => Line::from_format(format_args!("Angry. {now} of {all} points")),
        (Language::Portuguese, Mood::Happy) => Line::from_format(format_args!("Feliz. {now} de {all} pontos")),
        (Language::Portuguese, Mood::Calm) => Line::from_format(format_args!("Tranquilo. {now} de {all} pontos")),
        (Language::Portuguese, Mood::Angry) => Line::from_format(format_args!("Bravo. {now} de {all} pontos")),
    }
}

impl Area for Home {
    const CARD: Card = Card {
        name: "home",
        title: HOME,
        icon: Icon::House,
        is_in_menu: false,
        entries: &[
            Entry { name: "read", words: tabs::READ },
            Entry { name: "favorites", words: tabs::FAVORITES },
            Entry { name: "remotes", words: tabs::REMOTES },
            Entry { name: "cards", words: tabs::CARDS },
            Entry { name: "more", words: tabs::MORE },
            Entry { name: "dolphin", words: DOLPHIN },
            Entry { name: "clock", words: CLOCK },
            Entry { name: "passport", words: DOLPHIN },
            Entry { name: "start.language", words: start::INTRO },
            Entry { name: "edit.favorites", words: What::List(List::Favorites).title() },
            Entry { name: "edit.menu", words: What::List(List::Menu).title() },
            Entry { name: "edit.arrows", words: What::Arrows.title() },
        ],
        files: &[],
        operations: &[],
        guests: &[&BATTERY_LOW, &BATTERY_EMPTY, &CRASH, &NO_POWER, &ALARM, &OTHER_VERSION, &NO_KEYS],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        let To::Screen(At { entry, row, .. }) = to else { return None };
        let from = Under::Tabs;
        let mut tab = Tab::Favorites;
        let mut edits = None;
        let screen = match entry {
            "" => Screen::First,
            "dolphin" => Screen::Dolphin,
            "clock" => Screen::Clock { from },
            "passport" => Screen::Passport { from },
            "record" => Screen::Record { is_read: false, scroll: Scroll::default() },
            "start" => Screen::Start(Start::go_on(around)),
            "start.language" => Screen::Start(Start::again(around)),
            name => {
                edits = What::of(name);
                if edits.is_none() {
                    tab = Tab::ALL.into_iter().find(|one| one.name() == name)?;
                }
                Screen::Tabs
            }
        };
        // Made in one place, because each one more would take its several kilobytes of the stack.
        let mut home = Self::on(screen);
        home.tab = tab;
        if let Some(what) = edits {
            home.edits(what, Page::Rows);
            home.editor.row = row.unwrap_or(0);
        } else if matches!(home.screen, Screen::Tabs) {
            home.selected[tab as usize] = row.unwrap_or(0);
        }
        home.begin(around);
        Some(home)
    }

    fn nature(&self) -> Nature {
        match &self.screen {
            Screen::Clock { .. } => Nature { is_awaited: true, ..Nature::STILL },
            Screen::Dolphin if self.stage.is_news() => {
                Nature { end: Some(End::Mark(dolphin::SAYS_FOR)), ..Nature::STILL }
            }
            Screen::Level { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(CELEBRATES)), ..Nature::STILL }
            }
            Screen::Removed { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(CAN_UNDO)), ..Nature::STILL }
            }
            // No time ends it. The quick panel over it does.
            Screen::Start(start) if start.is_lesson() => Nature { end: Some(End::Screen(u32::MAX)), ..Nature::STILL },
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let message = |picture, heading, body| {
            let (heading, body) = (sight.say(heading), sight.say(body));
            Content::Message(Message { picture, heading, body, progress: None })
        };
        let press = |words| Some(Action::press(sight.say(words)));
        let is_first_dolphin = begins_with_dolphin(sight.settings);
        match &self.screen {
            Screen::First if is_first_dolphin && !sight.settings.home.knows_arrows => edit::show_arrows(0, to, sight),
            Screen::First if is_first_dolphin => self.stage.show(to, sight),
            Screen::First | Screen::Tabs => self.show_tabs(to, sight),
            Screen::Dolphin => self.stage.show(to, sight),
            Screen::Menu { style } => self.show_menu(*style, to, sight),
            Screen::Arrows { selected } => edit::show_arrows(*selected, to, sight),
            Screen::Clock { .. } => self.show_clock(to, sight),
            Screen::Passport { .. } => self.show_passport(to, sight),
            Screen::Grows { scroll, .. } => {
                let notes = say_all(sight.language(), sight.home().dolphin.points());
                let page = oxiflipper_design::Page::new(sight.say(GROWS), scroll);
                let page = oxiflipper_design::Page { notes: notes.as_str(), ..page };
                to.view("passport.grows", &View::new(sight.say(HOW_IT_GROWS), Content::Page(page)));
            }
            Screen::Level { .. } => dolphin::show_level(to, sight),
            Screen::Gone { target, .. } => {
                let content = message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED);
                let action = press(REMOVE).map(Action::commits);
                let right = folder_of(target).filter(|_| sight.has("files")).and_then(|_| press(FILES));
                to.view("gone", &View { action, right, ..View::new(label(target, sight.language()), content) });
            }
            Screen::Removed { target, .. } => {
                let content = message(Picture::Icon(Icon::Check), REMOVED, ONLY_THE_ROW);
                to.view(
                    "removed",
                    &View { action: press(UNDO), ..View::new(label(target, sight.language()), content) },
                );
            }
            Screen::Problem { target, why, .. } => self.show_problem(target, *why, to, sight),
            Screen::Edit(page) => self.show_editor(page, to, sight),
            Screen::Start(start) => start.show(to, sight),
            Screen::Record { is_read, scroll } => {
                let (facts, count) = self.record.facts(sight.language());
                let content = match (is_read, count) {
                    (false, _) => Content::Loading(sight.say(common::OPENING)),
                    (true, 0) => message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED),
                    (true, count) => Content::Details(Details { facts: &facts[..count], scroll }),
                };
                to.view("record", &View::new(sight.say(common::DETAILS), content));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        // A key is for what the person sees, so it stays that.
        if matches!(self.screen, Screen::First) {
            self.screen = Screen::Tabs;
        }
        let is_back = touch == Touch::Press(Key::Back);
        match &mut self.screen {
            Screen::First | Screen::Tabs => self.touch_tabs(touch, is_ok, around),
            Screen::Dolphin => self.touch_dolphin(touch, around),
            Screen::Menu { style } => {
                let style = *style;
                self.touch_menu(style, touch, is_ok, around)
            }
            Screen::Arrows { selected } if is_ok || is_back => {
                around.change_device().home.knows_arrows = true;
                if is_ok && *selected == edit::CHANGES {
                    self.edits(What::Arrows, Page::Rows);
                    return Change::Opened.into();
                }
                self.goes(Screen::Dolphin)
            }
            Screen::Arrows { selected } => {
                let had = *selected;
                *selected = edit::step_arrows(had, touch);
                if *selected == had { Change::Stay.into() } else { Change::Moved.into() }
            }
            Screen::Clock { .. } if is_ok => {
                let is_set = around.condition().is_some_and(|condition| !condition.time.as_str().is_empty());
                Step::Go(Route::to(if is_set { ALARM_PAGE } else { CLOCK_PAGE }))
            }
            // Its portrait moves for as long as OK is held. When it can go up, a slow press does that as any other.
            Screen::Passport { .. } if touch == Touch::Hold(Key::Ok) && !around.home().dolphin.is_ready() => {
                Change::Stay.into()
            }
            Screen::Passport { from } if is_ok => {
                let from = *from;
                if around.home().dolphin.go_up() {
                    return self.goes(Screen::Level { from });
                }
                self.goes(Screen::Grows { from, scroll: Scroll::default() })
            }
            Screen::Grows { from, .. } if is_back => {
                self.screen = Screen::Passport { from: *from };
                Change::Returned.into()
            }
            Screen::Grows { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::Passport { .. } if touch == Touch::Press(Key::Down) && around.has(DOLPHIN_PAGE) => {
                Step::Go(Route::to(DOLPHIN_PAGE))
            }
            // Any key ends it.
            Screen::Level { from } if matches!(touch, Touch::Press(_)) => {
                let from = *from;
                self.screen = Screen::Passport { from };
                Change::Returned.into()
            }
            Screen::Gone { from, list, target } if is_ok => {
                let (from, list, target) = (*from, *list, target.clone());
                self.remove(from, list, target, around)
            }
            Screen::Gone { target, .. } if touch == Touch::Press(Key::Right) && around.has("files") => {
                let Some(folder) = folder_of(target) else { return Change::Stay.into() };
                self.led = Some(Target::Folder(folder.clone()));
                Step::Go(Route::Spot(Spot::new("files").about(folder)))
            }
            Screen::Problem { target, why: Why::NotSaved(_, again), .. } if is_ok => {
                let (target, again) = (target.clone(), *again);
                self.does_again(target, again, around)
            }
            Screen::Problem { why: Why::Full, .. } if is_ok => {
                self.screen = Screen::Edit(Page::Rows);
                Change::Opened.into()
            }
            Screen::Removed { from, list, target, row } if is_ok => {
                let (from, list, target, row) = (*from, *list, target.clone(), *row);
                self.put_back(from, list, target, row, around)
            }
            Screen::Edit(_) => self.touch_editor(touch, is_ok, around),
            Screen::Start(start) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver { reads } => {
                    *self = if reads { Self::at(Tab::Read, tabs::row_of_cards(around)) } else { Self::default() };
                    self.begin(around);
                    Change::Opened.into()
                }
            },
            Screen::Clock { from }
            | Screen::Passport { from, .. }
            | Screen::Problem { from, .. }
            | Screen::Gone { from, .. }
            | Screen::Removed { from, .. }
                if is_back =>
            {
                let from = *from;
                self.back_to(from)
            }
            Screen::Record { .. } if is_back => self.back_to(Under::Tabs),
            Screen::Record { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        match &mut self.screen {
            Screen::Start(start) => {
                start.did_it(around);
                Change::Opened.into()
            }
            Screen::Level { from } => {
                let from = *from;
                self.screen = Screen::Passport { from };
                Change::Returned.into()
            }
            Screen::Removed { from, .. } => {
                let from = *from;
                self.back_to(from)
            }
            Screen::Dolphin => {
                self.stage.end_news();
                Change::Keys.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn sd_card(&mut self, card: SdCard, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.stage.hear_of_card(card, around);
        self.rows.read_again();
        self.waits.looks_again();
        if let Screen::Start(start) = &mut self.screen {
            start.looks_again();
        }
        self.begin(around);
        Change::Moved.into()
    }

    /// What the person was about to do with a row could be for another one by now.
    fn lists_changed(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.rows.read_again();
        if matches!(self.screen, Screen::Edit(Page::Item { .. } | Page::Carries { .. })) {
            return self.back_to(Under::Editor);
        }
        Change::Moved.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            Screen::Record { is_read, .. } => *is_read = true,
            Screen::Start(start) => start.knows_nothing(true),
            Screen::First | Screen::Tabs if self.tab == Tab::Read => self.waits.is_read = true,
            Screen::Dolphin => self.stage.is_over(),
            _ => self.rows.is_over(Some(ProblemCode::Failed)),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::First | Screen::Tabs => match self.tab.source() {
                Some(source) => self.rows.work(source, self.selected()),
                None => (!self.waits.is_read).then_some(Work::Waits),
            },
            Screen::Edit(page) => self.edited(page).and_then(|(source, row)| self.rows.work(source, row)),
            Screen::Dolphin => self.stage.work().map(Work::Play),
            Screen::Menu { style } => {
                let seen = menu::seen(*style, self.on_menu, self.turn);
                self.rows.work_to_see(rows::Source::List(List::Menu), seen)
            }
            Screen::Start(start) if start.wants_things() => Some(Work::Things),
            Screen::Record { is_read: false, .. } => Some(Work::Record),
            _ => None,
        }
    }

    fn beside(&self, beside: Beside) -> Option<Work> {
        self.stage.plays().filter(|_| beside == Beside::Lock).map(Work::Play)
    }

    fn backdrop(&self) -> Option<&dyn Backdrop> {
        self.stage.has_picture().then_some(&self.stage as &dyn Backdrop)
    }

    fn begins(&mut self, work: &Work) {
        if matches!(work, Work::Rows { .. } | Work::Files { .. }) {
            self.rows.begins(work);
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        let is_of_tabs = matches!(work, Work::Rows { .. } | Work::Files { .. });
        match told {
            Told::Found(Found::Row { index, target, is_there }) if is_of_tabs => {
                let is_other = self.rows.put(rows::Entry { index, target, is_there });
                let selected = match &self.screen {
                    Screen::Edit(page) => self.edited(page).map(|(_, row)| row),
                    Screen::Menu { .. } => self.row_on_menu(&|screen| around.has(screen)),
                    _ => Some(within(self.selected(), self.rows.count.unwrap_or(usize::MAX))),
                };
                // What OK acts on is another thing now.
                if is_other && Some(index) == selected { Change::Moved.into() } else { Change::Stay.into() }
            }
            Told::Found(Found::Count(count)) if is_of_tabs => {
                let had = self.rows.count.replace(count);
                self.rows.is_read(count);
                self.begin(around);
                if had == Some(count) { Change::Stay.into() } else { Change::Moved.into() }
            }
            Told::Found(Found::Piece(piece)) => {
                self.stage.hear(piece);
                Change::Stay.into()
            }
            Told::Found(Found::Things(has_some)) => {
                if let Screen::Start(start) = &mut self.screen {
                    start.knows(has_some);
                }
                Change::Moved.into()
            }
            Told::Found(Found::Waits(waits)) => {
                let is_same = self.waits.all == waits.all;
                self.waits = waits;
                if is_same { Change::Stay.into() } else { Change::Moved.into() }
            }
            Told::Found(Found::Fact(fact, value)) => {
                self.record.put(fact, value);
                Change::Stay.into()
            }
            Told::Over(ending) if is_of_tabs => {
                let had = self.rows.problem;
                self.rows.is_over(match ending {
                    Ending::Done => None,
                    Ending::Stopped => Some(ProblemCode::Failed),
                    Ending::Failed(code) => Some(code),
                });
                if self.rows.problem == had { Change::Stay.into() } else { Change::Moved.into() }
            }
            // Without an answer the rows are those of before.
            Told::Over(_) if *work == Work::Waits => {
                self.waits.is_read = true;
                Change::Stay.into()
            }
            Told::Over(ending) => {
                match &mut self.screen {
                    _ if matches!(work, Work::Play(_)) => self.stage.is_over(),
                    Screen::Record { is_read, .. } => *is_read = true,
                    Screen::Start(start) if ending != Ending::Done => {
                        start.knows_nothing(ending != Ending::Failed(ProblemCode::NoCard));
                    }
                    _ => {}
                }
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        self.stage.try_again();
        self.rows.read_again();
        self.waits.looks_again();
        let target = self.led.take();
        match (with, target) {
            (Returned::Answer(answer), _) => self.picked(answer, around),
            (Returned::NotOpened(ProblemCode::TooManyOpen), Some(target)) => self.fail(target, Why::TooMany),
            (Returned::NotOpened(_), Some(target)) => self.fail(target, Why::NotHere),
            (Returned::NotOpened(_), None) => self.fail(Target::Place(Text::of("files")), Why::NotHere),
            _ => {
                if let Screen::Start(start) = &mut self.screen {
                    start.goes_on(around);
                }
                Change::Returned.into()
            }
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        tabs::scenes(give);
        let from = Under::Tabs;
        let gone = || Target::Thing(Line::of("/ext/subghz/Garagem.sub"));
        Stage::scenes(&mut |words, stage| give(words, Self { stage, ..Self::on(Screen::Dolphin) }));
        Self::menu_scenes(give);
        give("", Self::on(Screen::Arrows { selected: 0 }));
        give("", Self::on(Screen::Clock { from }));
        give("", Self::on(Screen::Passport { from }));
        give("", Self::on(Screen::Grows { from, scroll: Scroll::default() }));
        give("", Self::on(Screen::Level { from }));
        give("", Self::on(Screen::Gone { from, list: List::Favorites, target: gone() }));
        give("", Self::on(Screen::Removed { from, list: List::Favorites, target: gone(), row: 0 }));
        edit::scenes(give);
        let whys = [
            ("too-many", Why::TooMany),
            ("not-here", Why::NotHere),
            ("not-saved", Why::NotSaved(ProblemCode::Busy, Again::Takes)),
            ("full", Why::Full),
        ];
        for (words, why) in whys {
            give(words, Self::on(Screen::Problem { from, target: gone(), why }));
        }
        Start::scenes(&mut |start| give("", Self::on(Screen::Start(start))));
        let read = || Screen::Record { is_read: true, scroll: Scroll::default() };
        give("", Self { record: Record::made_up(), ..Self::on(read()) });
        give("nothing-kept", Self::on(read()));
    }
}

/// The menus of the other styles have the dolphin before them, as the tabs do for who chose that.
fn begins_with_dolphin(settings: &Settings) -> bool {
    settings.home.opens_on == OpensOn::Dolphin || menu::style(settings.look.menu).is_some()
}
