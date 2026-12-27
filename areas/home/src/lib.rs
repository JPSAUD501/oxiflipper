// SPDX-License-Identifier: GPL-3.0-only

//! The first screens of the device: the five tabs with the things of the person, the dolphin behind them with its eight
//! arrows, the clock, the passport, what comes the first time that the device is on, and what an update brought.

#![no_std]
#![forbid(unsafe_code)]

mod agent;
mod crashes;
mod dolphin;
mod edit;
mod fresh;
mod gifts;
mod guests;
mod keypad;
mod menu;
mod news;
mod record;
mod rows;
mod start;
mod tabs;
mod work;

use oxiflipper_design::{
    Action, Content, Cue, Details, Face, Icon, Key, Line, Message, Name, Picture, Portrait, Progress, Scroll, Signal,
    Style, Text, Touch, Turn, View, system::cross, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Action as Does, List, find, label};
use oxiflipper_ui::{
    Area, Around, Arrow, At, Backdrop, Beside, Both, Card, CardProblem, CardTrouble, Change, Dolphin, End, Ending,
    Entry, Language, Mood, Nature, NoOptions, Returned, Route, Says, SdCard, Settings, Shown, Sight, Spot, Stays, Step,
    Target, Title, To, Told, Wish,
    settings::OpensOn,
    words::{card, common},
};

use dolphin::Stage;
use edit::{Editor, Page, What};
use fresh::Fresh;
use guests::GOT_IT;
use record::Record;
use rows::Rows;
use start::Start;
use tabs::Tab;

pub use agent::{Known, Lists, answer, read};
pub use crashes::name_at as crash_name;
pub use dolphin::SAYS_FOR;
pub use gifts::gift;
pub use guests::{
    ALARM, BATTERY_EMPTY, BATTERY_LOW, BIRTHDAY, CRASH, Crash, FIRST, NO_KEYS, Notice, OTHER_VERSION, crash,
};
pub use news::{Changed, News};
pub use record::Fact;
pub use work::{Edge, Found, Shelf, Waits, Work, run};

const HOME: Both = Both("Home", "Início");
const DOLPHIN: Both = Both("Dolphin", "Golfinho");
const YOUR_DOLPHIN: Both = Both("Your dolphin", "Seu golfinho");
const ARROWS_OPEN: Both = Both("The arrows open things", "As setas abrem coisas");
const CHOOSE_THEM: Both = Both("Choose them in Settings, Home", "Escolha em Ajustes, Início");
const CLOCK: Both = Both("Clock", "Relógio");
const ALARMS: Both = Both("Alarm", "Alarme");
const NOT_SET: Both = Both("Not set yet", "Ainda sem hora");
const SET_IT: Both = Both("Set it", "Acertar");
const LOCK: Both = Both("Lock", "Bloquear");
const NO_PASSCODE: Both = Both("No passcode yet", "Ainda sem código");
const HOLDING_OPENS: Both = Both("Without one, holding Back opens it", "Sem ele, segurar Voltar abre");
const CHOOSE_ONE: Both = Both("Choose one", "Criar um");
const LOCK_NOW: Both = Both("Lock now", "Bloquear já");
const NOT_THERE: Both = Both("It is not there any more", "Não está mais lá");
const MOVED: Both = Both("Moved or deleted", "Mudou ou foi apagado");
const REMOVE: Both = Both("Remove", "Tirar");
const REMOVED: Both = Both("Removed", "Tirado");
const UNDO: Both = Both("Undo", "Desfazer");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const NOT_MADE: Both = Both("It was not made to open here", "Não foi feito para abrir aqui");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");
const IS_FULL: Both = Both("It is full", "Está cheio");
const TAKE_ONE_OUT: Both = Both("Take one out first", "Tire um antes");
const ON_THE_CARD: Both = Both("It is on the card. Put it in", "Ele fica no cartão. Coloque-o");
const SETTINGS: Both = Both("Settings", "Ajustes");
const ALL_POINTS: Both = Both("All points", "Todos");
const THIS_LEVEL: Both = Both("This level", "Este nível");
const LAST_LEVEL: Both = Both("The last level", "O último nível");
const NEW_LEVEL: Both = Both("A new level", "Nível novo");
const GO_UP: Both = Both("Go up", "Subir");

/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;
/// How long what comes by itself waits for somebody to be there before the device turns off.
const HOUR: u32 = 3_600_000;

const ALARM_PAGE: &str = "settings.clock";
const PASSCODE_PAGE: &str = "settings.lock.passcode";
const DOLPHIN_PAGE: &str = "settings.dolphin";
const REPAIR_PAGE: &str = "update.repair";
const TURN_OFF_PAGE: &str = "settings.battery.off";

#[derive(Stays)]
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
    /// When the first start ended, and the dolphin leapt from it to here.
    came: Option<u32>,
    /// How the device was held when something was last done here.
    turn: Turn,
    /// What came with an update was shown, and is still on the card.
    sweeps: bool,
}

impl Default for Home {
    fn default() -> Self {
        Self::on(Screen::First)
    }
}

/// Where a screen was opened, and where Back goes.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Under {
    Tabs,
    Dolphin,
    Editor,
    Menu(Style),
}

#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the path in")]
#[derive(Stays)]
enum Screen {
    /// The one that the person chose, which is known once the settings are back.
    First,
    Tabs,
    Dolphin,
    /// In the place of the tabs, for who wants it so.
    Menu {
        style: Style,
    },
    /// What the arrows do there, once.
    Arrows,
    Clock {
        from: Under,
    },
    Passport {
        from: Under,
        shows_all: bool,
    },
    Level {
        from: Under,
    },
    /// The lock was asked for with a passcode that nobody chose.
    NoPasscode {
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
    Fresh(Fresh),
    /// What is known of the problem that made the device start again.
    Record {
        is_read: bool,
        scroll: Scroll,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Why {
    TooMany,
    NotHere,
    /// The list could not be changed.
    NotSaved,
    Full,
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
            came: None,
            turn: Turn::Landscape,
            sweeps: false,
        }
    }

    fn at(tab: Tab, row: usize) -> Self {
        let mut home = Self { tab, ..Self::on(Screen::Tabs) };
        home.selected[tab as usize] = row;
        home
    }

    const fn under(&self) -> Under {
        match self.screen {
            Screen::Dolphin | Screen::Arrows => Under::Dolphin,
            Screen::Edit(_) => Under::Editor,
            Screen::Menu { style } => Under::Menu(style),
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
        self.screen = if around.settings().home.knows_arrows { Screen::Dolphin } else { Screen::Arrows };
    }

    /// As if the device had just started, on this screen.
    fn begin_on(&mut self, screen: Screen) {
        (self.screen, self.tab, self.selected) = (screen, Tab::Favorites, [0; Tab::ALL.len()]);
        self.rows = Rows::default();
        self.record = Record::default();
        self.waits = Waits::default();
        self.editor = Editor::FIRST;
        (self.led, self.on_menu, self.tabs_from, self.came, self.sweeps) = (None, 0, None, None, false);
    }

    /// The first screen, once it is known which one that is, and what goes by the settings on any of them.
    fn begin(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if matches!(self.screen, Screen::First) {
            if begins_with_dolphin(around.settings()) {
                self.end_of_way(around);
            } else {
                self.screen = Screen::Tabs;
            }
        }
        self.turn = around.settings().turn;
        self.stage.follow(around);
    }

    fn follow_fresh(&mut self, next: fresh::Next, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match next {
            fresh::Next::Stays(change) => change.into(),
            fresh::Next::Goes(screen) => Step::Go(Route::to(screen)),
            fresh::Next::IsOver { sweeps } => {
                let was_quiet = matches!(&self.screen, Screen::Fresh(fresh) if fresh.is_quiet());
                (self.screen, self.sweeps) = (Screen::First, sweeps);
                self.begin(around);
                if was_quiet { Change::Moved.into() } else { Change::Returned.into() }
            }
        }
    }

    fn fail(&mut self, target: Target, why: Why) -> Step {
        let from = self.under();
        self.goes(Screen::Problem { from, target, why })
    }

    /// The list could not be changed.
    fn not_saved(&mut self, target: Target, code: ProblemCode, around: &Around<'_, '_, NoOptions>) -> Step {
        match CardTrouble::of(code) {
            Some(trouble) => trouble_with(&target, trouble, around.settings().language),
            None => self.fail(target, Why::NotSaved),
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
            Some(Does::Dolphin) => return self.goes(Screen::Passport { from, shows_all: false }),
            Some(Does::Lock) if around.settings().code.is_none() => return self.goes(Screen::NoPasscode { from }),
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
            Touch::Press(Key::Ok) if self.stage.lacks_files(around.condition()) && around.has(REPAIR_PAGE) => {
                self.stage.press(Key::Ok, around.now);
                return Step::Go(Route::to(REPAIR_PAGE));
            }
            Touch::Press(Key::Ok) => {
                match menu::style(around.settings().look.menu) {
                    Some(style) => self.open_menu(style),
                    None => (self.screen, self.tabs_from) = (Screen::Tabs, None),
                }
                return Change::Opened.into();
            }
            Touch::Hold(Key::Ok) => {
                self.stage.wants_another(around.now);
                return Change::Stay.into();
            }
            Touch::Press(key) => (key, false),
            Touch::Hold(key) => (key, true),
            Touch::Repeat(_) | Touch::Release(_) => return Change::Stay.into(),
        };
        self.stage.press(key, around.now);
        // The dolphin says so on the screen.
        if (key, is_held) == (Key::Right, false) && around.home().dolphin.go_up() {
            return self.goes(Screen::Level { from: Under::Dolphin });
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
            Err(code) => self.not_saved(target, code, around),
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
            Err(code) => self.not_saved(target, code, around),
        }
    }

    fn show_clock(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let has_page = sight.has(ALARM_PAGE);
        let action = |words| has_page.then(|| Action::press(sight.say(words)));
        let Some(condition) = sight.condition().filter(|condition| !condition.time.as_str().is_empty()) else {
            let message =
                Message { picture: Picture::Icon(Icon::Clock), heading: sight.say(NOT_SET), body: "", progress: None };
            let view = View::new(sight.say(CLOCK), Content::Message(message));
            return to.view("clock", &View { action: action(SET_IT), ..view });
        };
        let date = condition.date.map(|date| date.say(sight.language()));
        let heading = date.as_ref().map_or("", |date| date.as_str());
        let picture = Picture::Number(condition.time.as_str());
        let message = Message { picture, heading, body: condition.half(), progress: None };
        let view = View::new(sight.say(CLOCK), Content::Message(message));
        to.view("clock", &View { action: action(ALARMS), ..view });
    }

    fn show_passport(&self, shows_all: bool, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let dolphin = &sight.home().dolphin;
        let language = sight.language();
        let level = say_level(language, dolphin.level());
        let is_ready = dolphin.is_ready();
        let (body, percent) = match dolphin.progress() {
            _ if shows_all => (say_all(language, dolphin.points()), None),
            None => (Line::of(sight.say(LAST_LEVEL)), None),
            Some((now, all)) => (say_points(language, dolphin.mood(), now, all), Some((now * 100 / all.max(1)) as u8)),
        };
        let is_out = sight.card() == Some(SdCard::Missing);
        let message = Message {
            picture: Picture::Portrait(portrait(dolphin)),
            heading: if is_ready { sight.say(NEW_LEVEL) } else { level.as_str() },
            body: if is_out && !shows_all { sight.say(card::MISSING) } else { body.as_str() },
            progress: percent.filter(|_| !is_out).map(Progress::Paused),
        };
        let name = sight.condition().map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let does = match (is_ready, shows_all) {
            (true, _) => GO_UP,
            (false, true) => THIS_LEVEL,
            (false, false) => ALL_POINTS,
        };
        let more = sight.has(DOLPHIN_PAGE).then(|| sight.say(SETTINGS));
        let view = View::new(Name(name.unwrap_or("Oxiflipper")), Content::Message(message));
        to.view("passport", &View { action: Some(Action::press(sight.say(does))), more, ..view });
    }

    fn show_problem(&self, target: &Target, why: Why, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (icon, heading, body) = match why {
            Why::TooMany => (Icon::Warning, DOES_NOT_OPEN, common::TOO_MANY),
            Why::NotHere => (Icon::Warning, DOES_NOT_OPEN, NOT_MADE),
            Why::NotSaved => (Icon::Warning, NOT_SAVED, common::TRY_AGAIN),
            Why::Full => (Icon::Warning, IS_FULL, TAKE_ONE_OUT),
        };
        let (heading, body) = (sight.say(heading), sight.say(body));
        let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
        to.view("problem", &View::new(label(target, sight.language()), Content::Message(message)));
    }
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

/// Each level has its own, and the face is its mood.
fn portrait(dolphin: &Dolphin) -> Portrait {
    let face = match dolphin.mood() {
        Mood::Happy => Face::Happy,
        Mood::Calm => Face::Calm,
        Mood::Angry => Face::Angry,
    };
    Portrait { level: dolphin.level(), face }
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
            Entry { name: "start.greeting", words: start::INTRO },
            Entry { name: "edit.favorites", words: What::List(List::Favorites).title() },
            Entry { name: "edit.menu", words: What::List(List::Menu).title() },
            Entry { name: "edit.arrows", words: What::Arrows.title() },
        ],
        files: &[],
        operations: &[],
        guests: &[&BATTERY_LOW, &BATTERY_EMPTY, &CRASH, &ALARM, &OTHER_VERSION, &NO_KEYS, &FIRST, &BIRTHDAY],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, row, .. }) = to else { return None };
        let from = Under::Tabs;
        let mut tab = Tab::Favorites;
        let mut edits = None;
        let screen = match entry {
            "" => Screen::First,
            "dolphin" => Screen::Dolphin,
            "clock" => Screen::Clock { from },
            "passport" => Screen::Passport { from, shows_all: false },
            "record" => Screen::Record { is_read: false, scroll: Scroll::default() },
            "start" => Screen::Start(Start::go_on(around)),
            "start.greeting" => Screen::Start(Start::again(around)),
            "news" => Screen::Fresh(Fresh::new(around.settings().language, false)),
            name => {
                edits = What::of(name);
                if edits.is_none() {
                    tab = Tab::ALL.into_iter().find(|one| one.name() == name)?;
                }
                Screen::Tabs
            }
        };
        self.begin_on(screen);
        self.tab = tab;
        match edits {
            Some(what) => {
                self.edits(what, Page::Rows);
                self.editor.row = row.unwrap_or(0);
            }
            None if matches!(self.screen, Screen::Tabs) => self.selected[tab as usize] = row.unwrap_or(0),
            None => {}
        }
        self.begin(around);
        Some(())
    }

    fn nature(&self) -> Nature {
        match &self.screen {
            Screen::Clock { .. } => Nature { is_awaited: true, ..Nature::STILL },
            Screen::Dolphin if self.stage.is_news() => {
                Nature { end: Some(End::Mark(dolphin::SAYS_FOR)), ..Nature::STILL }
            }
            Screen::Level { .. } => Nature {
                says: Says::Signal(Signal::Done),
                end: Some(End::Screen(CELEBRATES)),
                cue: Some(Cue::LevelUp),
                ..Nature::STILL
            },
            Screen::Removed { .. } => Nature { says: Says::Signal(Signal::Done), ..Nature::STILL },
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
            Screen::Start(start) => start.nature(),
            Screen::Fresh(fresh) => fresh.nature(),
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
        let is_first = match &self.screen {
            Screen::First => true,
            Screen::Fresh(fresh) => fresh.is_quiet(),
            _ => false,
        };
        match &self.screen {
            _ if is_first && is_first_dolphin && !sight.settings.home.knows_arrows => show_arrows(to, sight),
            _ if is_first && is_first_dolphin => self.stage.show(to, sight),
            _ if is_first => self.show_tabs(to, sight),
            Screen::First | Screen::Tabs => self.show_tabs(to, sight),
            Screen::Dolphin => self.stage.show(to, sight),
            Screen::Menu { style } => self.show_menu(*style, to, sight),
            Screen::Arrows => show_arrows(to, sight),
            Screen::Clock { .. } => self.show_clock(to, sight),
            Screen::Passport { shows_all, .. } => self.show_passport(*shows_all, to, sight),
            Screen::Level { .. } => dolphin::show_level(to, sight),
            Screen::NoPasscode { .. } => {
                let content = message(Picture::Icon(Icon::Lock), NO_PASSCODE, HOLDING_OPENS);
                let has_page = sight.has(PASSCODE_PAGE);
                let (action, right) =
                    if has_page { (press(CHOOSE_ONE), press(LOCK_NOW)) } else { (press(LOCK_NOW), None) };
                to.view("lock.none", &View { action, right, ..View::new(sight.say(LOCK), content) });
            }
            Screen::Gone { target, .. } => {
                let content = message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED);
                let action = press(REMOVE).map(Action::commits);
                to.view("gone", &View { action, ..View::new(label(target, sight.language()), content) });
            }
            Screen::Removed { target, .. } => {
                let content = message(Picture::Icon(Icon::Check), REMOVED, Both("", ""));
                to.view(
                    "removed",
                    &View { action: press(UNDO), ..View::new(label(target, sight.language()), content) },
                );
            }
            Screen::Problem { target, why, .. } => self.show_problem(target, *why, to, sight),
            Screen::Edit(page) => self.show_editor(page, to, sight),
            Screen::Start(start) => start.show(to, sight),
            Screen::Fresh(fresh) => fresh.show(to, sight),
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
        if let Some(since) = self.came {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), false));
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        // The person did not wait, and hears of it the next time.
        if matches!(&self.screen, Screen::Fresh(fresh) if fresh.is_quiet()) {
            self.screen = Screen::First;
        }
        self.begin(around);
        self.came = None;
        let is_back = touch == Touch::Press(Key::Back);
        match &mut self.screen {
            Screen::First | Screen::Tabs => self.touch_tabs(touch, is_ok, around),
            Screen::Dolphin => self.touch_dolphin(touch, around),
            Screen::Menu { style } => {
                let style = *style;
                self.touch_menu(style, touch, is_ok, around)
            }
            Screen::Arrows if is_ok || is_back => {
                around.change_device().home.knows_arrows = true;
                self.goes(Screen::Dolphin)
            }
            Screen::Clock { .. } if is_ok => Step::Go(Route::to(ALARM_PAGE)),
            // Its portrait moves for as long as OK is held. When it can go up, a slow press does that as any other.
            Screen::Passport { .. } if touch == Touch::Hold(Key::Ok) && !around.home().dolphin.is_ready() => {
                Change::Stay.into()
            }
            Screen::Passport { from, shows_all } if is_ok => {
                let from = *from;
                if around.home().dolphin.go_up() {
                    return self.goes(Screen::Level { from });
                }
                *shows_all = !*shows_all;
                Change::Moved.into()
            }
            Screen::Passport { .. } if touch == Touch::Press(Key::Down) && around.has(DOLPHIN_PAGE) => {
                Step::Go(Route::to(DOLPHIN_PAGE))
            }
            // Any key ends it.
            Screen::Level { from } if matches!(touch, Touch::Press(_)) => {
                let from = *from;
                self.screen = Screen::Passport { from, shows_all: false };
                Change::Returned.into()
            }
            Screen::NoPasscode { .. } if is_ok && around.has(PASSCODE_PAGE) => Step::Go(Route::to(PASSCODE_PAGE)),
            Screen::NoPasscode { from } if is_ok || touch == Touch::Press(Key::Right) && around.has(PASSCODE_PAGE) => {
                let from = *from;
                around.asks(Wish::LockKeys);
                self.back_to(from)
            }
            Screen::Gone { from, list, target } if is_ok => {
                let (from, list, target) = (*from, *list, target.clone());
                self.remove(from, list, target, around)
            }
            Screen::Removed { from, list, target, row } if is_ok => {
                let (from, list, target, row) = (*from, *list, target.clone(), *row);
                self.put_back(from, list, target, row, around)
            }
            Screen::Edit(_) => self.touch_editor(touch, is_ok, around),
            Screen::Start(start) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver if start.is_again() => {
                    self.begin_on(Screen::First);
                    self.came = Some(around.now);
                    self.begin(around);
                    Change::Opened.into()
                }
                start::Next::IsOver => {
                    self.begin_on(Screen::Fresh(Fresh::new(around.settings().language, true)));
                    self.came = Some(around.now);
                    Change::Opened.into()
                }
            },
            Screen::Fresh(fresh) => {
                let next = fresh.touch(touch, is_ok, around);
                self.follow_fresh(next, around)
            }
            Screen::Clock { from }
            | Screen::Passport { from, .. }
            | Screen::NoPasscode { from }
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
            Screen::Fresh(fresh) => fresh.end(),
            Screen::Level { from } => {
                let from = *from;
                self.screen = Screen::Passport { from, shows_all: false };
                return Change::Returned.into();
            }
            Screen::Start(start) => {
                start.end_greeting(around);
                return Change::Opened.into();
            }
            Screen::Dolphin => {
                self.stage.end_news(around.now);
                return Change::Keys.into();
            }
            _ => {}
        }
        Change::Stay.into()
    }

    fn sd_card(&mut self, card: SdCard, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.stage.hear_of_card(card, around);
        self.rows.read_again();
        self.waits.looks_again();
        if let Screen::Start(start) = &mut self.screen {
            start.looks_again();
        }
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
    fn stop(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.sweeps = false;
        match &mut self.screen {
            Screen::Fresh(_) => return self.follow_fresh(fresh::Next::IsOver { sweeps: false }, around),
            Screen::Record { is_read, .. } => *is_read = true,
            Screen::Start(start) => start.knows_nothing(true),
            Screen::First | Screen::Tabs if self.tab == Tab::Read => self.waits.is_read = true,
            Screen::Dolphin => self.stage.is_over(),
            _ => self.rows.is_over(Some(ProblemCode::Failed)),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        if self.sweeps {
            return Some(Work::Sweep);
        }
        match &self.screen {
            Screen::Fresh(fresh) => fresh.work(),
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
                let is_other = self.rows.put(rows::Entry::new(index, target, is_there));
                let selected = match &self.screen {
                    Screen::Edit(page) => self.edited(page).map(|(_, row)| row),
                    Screen::Menu { .. } => self.row_on_menu(&|screen| around.has(screen)),
                    _ => Some(within(self.selected(), self.rows.count.unwrap_or(usize::MAX))),
                };
                // What OK acts on is another thing now.
                if is_other && Some(index) == selected { Change::Moved.into() } else { Change::Stay.into() }
            }
            Told::Found(Found::Its { index, its }) => {
                self.rows.put_its(index, its);
                Change::Stay.into()
            }
            Told::Found(Found::Count(count)) if is_of_tabs => {
                let had = self.rows.count.replace(count);
                self.rows.is_read(count);
                if had == Some(count) { Change::Stay.into() } else { Change::Moved.into() }
            }
            Told::Found(Found::Piece(piece)) => {
                self.stage.hear(piece);
                Change::Stay.into()
            }
            Told::Found(Found::Things(has_some)) => {
                if let Screen::Start(start) = &mut self.screen {
                    start.knows(has_some, around);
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
            Told::Over(_) if *work == Work::Sweep => {
                self.sweeps = false;
                Change::Stay.into()
            }
            Told::Found(found) if let Screen::Fresh(fresh) = &mut self.screen => fresh.finds(&found).into(),
            Told::Over(ending) if let Screen::Fresh(fresh) = &mut self.screen => {
                let next = fresh.is_over(work, ending);
                self.follow_fresh(next, around)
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
                // It was chosen for this.
                if let Screen::NoPasscode { from } = self.screen
                    && around.settings().code.is_some()
                {
                    around.asks(Wish::Lock);
                    return self.back_to(from);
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
        give("", Self::on(Screen::Arrows));
        give("", Self::on(Screen::Clock { from }));
        give("", Self::on(Screen::Passport { from, shows_all: false }));
        give("all-points", Self::on(Screen::Passport { from, shows_all: true }));
        give("", Self::on(Screen::Level { from }));
        give("", Self::on(Screen::NoPasscode { from }));
        give("", Self::on(Screen::Gone { from, list: List::Favorites, target: gone() }));
        give("", Self::on(Screen::Removed { from, list: List::Favorites, target: gone(), row: 0 }));
        edit::scenes(give);
        let whys =
            [("too-many", Why::TooMany), ("not-here", Why::NotHere), ("not-saved", Why::NotSaved), ("full", Why::Full)];
        for (words, why) in whys {
            give(words, Self::on(Screen::Problem { from, target: gone(), why }));
        }
        Start::scenes(&mut |start| give("", Self::on(Screen::Start(start))));
        Fresh::scenes(&mut |words, fresh| give(words, Self::on(Screen::Fresh(fresh))));
        let read = || Screen::Record { is_read: true, scroll: Scroll::default() };
        give("", Self { record: Record::made_up(), ..Self::on(read()) });
        give("nothing-kept", Self::on(read()));
    }
}

/// The menus of the other styles have the dolphin before them, as the tabs do for who chose that.
fn begins_with_dolphin(settings: &Settings) -> bool {
    settings.home.opens_on == OpensOn::Dolphin || menu::style(settings.look.menu).is_some()
}

fn show_arrows(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let (heading, body) = (sight.say(ARROWS_OPEN), sight.say(CHOOSE_THEM));
    let invite = Content::Invite(Message { picture: Picture::Dolphin, heading, body, progress: None });
    let action = Some(Action::press(sight.say(GOT_IT)));
    to.view("arrows", &View { action, ..View::new(sight.say(YOUR_DOLPHIN), invite) });
}
