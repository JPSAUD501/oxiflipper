// SPDX-License-Identifier: GPL-3.0-only

//! The first screens of the device: the five tabs with the things of the person, the dolphin behind them with its eight
//! arrows, the clock, the passport, and what comes the first time that the device is on.

#![no_std]
#![forbid(unsafe_code)]

mod dolphin;
mod guests;
mod menu;
mod record;
mod rows;
mod shared;
mod start;
mod tabs;
mod words;
mod work;

use oxiflipper_design::{
    Action, Content, Details, Icon, Key, Label, Line, Message, Name, Picture, Progress, Scroll, Signal, Style, Touch,
    Turn, View, brand::MARK,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Action as Does, List, find, label};
use oxiflipper_ui::{
    Area, Around, Arrow, At, Card, CardProblem, CardTrouble, Change, End, Ending, Entry, Language, Mood, Nature,
    NoOptions, Returned, Route, Says, SdCard, Settings, Shown, Sight, Spot, Stays, Step, Target, Title, To, Told, Wish,
    settings::OpensOn,
};

use dolphin::Stage;
use oxiflipper_animations::Picture as NextPicture;
use record::Record;
use rows::Rows;
use shared::Shared;
use start::Start;
use tabs::Tab;
use words::*;

pub use guests::{ALARM, BATTERY_EMPTY, BATTERY_LOW, CRASH, Crash, NO_KEYS, NO_POWER, Notice, OTHER_VERSION, crash};
pub use record::Fact;
pub use work::{Edge, Found, Part, Shelf, Work, run};

/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;

const ALARM_PAGE: &str = "settings.clock";
const PASSCODE_PAGE: &str = "settings.lock.passcode";
const DOLPHIN_PAGE: &str = "settings.dolphin";
const TURN_OFF_PAGE: &str = "settings.battery.off";

#[derive(Stays)]
pub struct Home {
    screen: Screen,
    tab: Tab,
    /// Of each tab, so that each is as the person left it.
    selected: [usize; Tab::ALL.len()],
    /// Of the tab that is on.
    rows: Rows,
    shared: Shared,
    /// What the person opened from here, until it is known whether it opened. On a screen about one thing it is that one,
    /// and nothing opens from there.
    about: Option<Target>,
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
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Under {
    Tabs,
    Dolphin,
    Menu(Style),
}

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
    },
    Removed {
        from: Under,
        list: List,
        row: usize,
    },
    /// Something did not open.
    Problem {
        from: Under,
        why: Why,
    },
    Start(Start),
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
}

impl Home {
    fn on(screen: Screen) -> Self {
        Self {
            screen,
            tab: Tab::Favorites,
            selected: [0; Tab::ALL.len()],
            rows: Rows::default(),
            shared: Shared::default(),
            about: None,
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
            Screen::Dolphin | Screen::Arrows => Under::Dolphin,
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
            self.tab = tab;
            self.forget_rows();
        }
    }

    fn forget_rows(&mut self) {
        self.rows = Rows::default();
        self.shared.forget_rows();
    }

    fn put_row(&mut self, index: usize, target: &Target, is_there: bool) -> bool {
        let near = if matches!(self.screen, Screen::Menu { .. }) { self.row_near() } else { self.selected() };
        self.shared.rows_mut().is_some_and(|rows| self.rows.put(rows, index, (target, is_there), near))
    }

    fn has_rows(&mut self, count: usize) {
        if let Some(rows) = self.shared.rows_mut() {
            self.rows.is_read(rows, count);
        }
    }

    fn goes(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    const fn is_about_one(&self) -> bool {
        matches!(self.screen, Screen::Gone { .. } | Screen::Removed { .. } | Screen::Problem { .. })
    }

    fn goes_about(&mut self, target: Target, screen: Screen) -> Step {
        self.about = Some(target);
        self.goes(screen)
    }

    fn back_to(&mut self, from: Under) -> Step {
        self.about = None;
        match from {
            Under::Tabs => self.screen = Screen::Tabs,
            Under::Dolphin => self.screen = Screen::Dolphin,
            Under::Menu(style) => self.open_menu(style),
        }
        Change::Returned.into()
    }

    /// To the end of the way. The first time it says what is new there.
    fn end_of_way(&mut self, around: &Around<'_, '_, NoOptions>) {
        self.screen = if around.settings().home.knows_arrows { Screen::Dolphin } else { Screen::Arrows };
    }

    /// As if the device had just started, on this screen. Only the dolphin goes on where it stood.
    fn begin_on(&mut self, screen: Screen) {
        (self.screen, self.tab, self.selected) = (screen, Tab::Favorites, [0; Tab::ALL.len()]);
        self.forget_rows();
        (self.about, self.on_menu, self.tabs_from) = (None, 0, None);
        self.stage.try_again();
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

    fn fail(&mut self, target: Target, why: Why) -> Step {
        let from = self.under();
        self.goes_about(target, Screen::Problem { from, why })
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
                        Under::Tabs => {}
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
            Target::Mod(name) => Route::Spot(Spot::new("mods").about(Line::of(name.as_str()))),
        };
        self.about = Some(target.clone());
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
            Some(Does::ThisFlipper) => "settings.about",
            Some(Does::TurnOff) => TURN_OFF_PAGE,
            Some(Does::DeleteAll) => "settings.wipe",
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
            self.about = Some(target.clone());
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
        if (key, is_held) == (Key::Right, false) && around.home().dolphin.go_up() {
            return self.goes(Screen::Level { from: Under::Dolphin });
        }
        match around.home().arrows.get(Arrow { key, is_held }).cloned() {
            Some(target) => self.lead(&target, around),
            None => Change::Stay.into(),
        }
    }

    fn remove(&mut self, from: Under, list: List, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(from) };
        let home = match list {
            List::Favorites => around.favorites(),
            List::Menu => &mut around.home().menu,
        };
        let removed = home.remove(&target);
        self.rows.read_again();
        match removed {
            Ok(Some(row)) => self.goes_about(target, Screen::Removed { from, list, row }),
            Ok(None) => self.back_to(from),
            Err(code) => self.not_saved(target, code, around),
        }
    }

    fn put_back(&mut self, from: Under, list: List, row: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(from) };
        let home = match list {
            List::Favorites => around.favorites(),
            List::Menu => &mut around.home().menu,
        };
        let added = home.add(target.clone(), Some(row));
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
            picture: Picture::Large(&MARK),
            heading: if is_ready { sight.say(NEW_LEVEL) } else { level.as_str() },
            body: if is_out && !shows_all { sight.say(CARD_MISSING) } else { body.as_str() },
            progress: percent.filter(|_| !is_out).map(Progress::Known),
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

    /// The name of what the screen is about. It is ours for a place.
    fn name_of(&self, language: Language) -> Label<'_> {
        self.about.as_ref().map_or(Name("").into(), |target| label(target, language))
    }

    fn show_problem(&self, why: Why, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (icon, heading, body) = match why {
            Why::TooMany => (Icon::Warning, DOES_NOT_OPEN, TOO_MANY),
            Why::NotHere => (Icon::Warning, DOES_NOT_OPEN, NOT_MADE),
            Why::NotSaved => (Icon::Warning, NOT_SAVED, TRY_AGAIN),
        };
        let (heading, body) = (sight.say(heading), sight.say(body));
        let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
        to.view("problem", &View::new(self.name_of(sight.language()), Content::Message(message)));
    }
}

/// The thing is there, and the card that has it is not. The person is where they were once it is back.
fn trouble_with(target: &Target, trouble: CardTrouble, language: Language) -> Step {
    let name = Line::of(label(target, language).text());
    Step::Card(trouble.titled(Title::Theirs(name)).saying(const { ON_THE_CARD.both() }))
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
        title: HOME.both(),
        icon: Icon::House,
        is_in_menu: false,
        entries: &[
            Entry { name: "read", words: READ.both() },
            Entry { name: "favorites", words: FAVORITES.both() },
            Entry { name: "remotes", words: REMOTES.both() },
            Entry { name: "cards", words: CARDS.both() },
            Entry { name: "more", words: MORE.both() },
            Entry { name: "dolphin", words: DOLPHIN.both() },
            Entry { name: "clock", words: CLOCK.both() },
            Entry { name: "passport", words: DOLPHIN.both() },
            Entry { name: "start.language", words: INTRO.both() },
        ],
        files: &[],
        operations: &[],
        guests: &[&BATTERY_LOW, &BATTERY_EMPTY, &CRASH, &NO_POWER, &ALARM, &OTHER_VERSION, &NO_KEYS],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, row, .. }) = to else { return None };
        let from = Under::Tabs;
        let (mut tab, mut selected) = (Tab::Favorites, 0);
        let screen = match entry {
            "" => Screen::First,
            "dolphin" => Screen::Dolphin,
            "clock" => Screen::Clock { from },
            "passport" => Screen::Passport { from, shows_all: false },
            "record" => Screen::Record { is_read: false, scroll: Scroll::default() },
            "start" => Screen::Start(Start::go_on(around)),
            "start.language" => Screen::Start(Start::again(around)),
            name => {
                tab = Tab::ALL.into_iter().find(|one| one.name() == name)?;
                selected = row.unwrap_or(0);
                Screen::Tabs
            }
        };
        self.begin_on(screen);
        self.tab = tab;
        self.selected[tab as usize] = selected;
        self.begin(around);
        Some(())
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
            Screen::Removed { .. } => Nature { says: Says::Signal(Signal::Done), ..Nature::STILL },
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
            Screen::First if is_first_dolphin && !sight.settings.home.knows_arrows => show_arrows(to, sight),
            Screen::First if is_first_dolphin => self.stage.show(to, sight),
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
            Screen::Gone { .. } => {
                let content = message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED);
                let action = press(REMOVE).map(Action::commits);
                to.view("gone", &View { action, ..View::new(self.name_of(sight.language()), content) });
            }
            Screen::Removed { .. } => {
                let content = message(Picture::Icon(Icon::Check), REMOVED, NOTHING_MORE);
                to.view("removed", &View { action: press(UNDO), ..View::new(self.name_of(sight.language()), content) });
            }
            Screen::Problem { why, .. } => self.show_problem(*why, to, sight),
            Screen::Start(start) => start.show(to, sight),
            Screen::Record { is_read, scroll } => {
                let read = self.shared.record().map(|record| record.facts(sight.language()));
                let content = match (is_read, &read) {
                    (false, _) => Content::Loading(sight.say(OPENING)),
                    (true, Some((facts, count))) if *count > 0 => {
                        Content::Details(Details { facts: &facts[..*count], scroll })
                    }
                    (true, _) => message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED),
                };
                to.view("record", &View::new(sight.say(DETAILS), content));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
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
            Screen::Gone { from, list } if is_ok => {
                let (from, list) = (*from, *list);
                self.remove(from, list, around)
            }
            Screen::Removed { from, list, row } if is_ok => {
                let (from, list, row) = (*from, *list, *row);
                self.put_back(from, list, row, around)
            }
            Screen::Start(start) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver => {
                    self.begin_on(Screen::First);
                    self.begin(around);
                    Change::Opened.into()
                }
            },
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
        match self.screen {
            Screen::Level { from } => {
                self.screen = Screen::Passport { from, shows_all: false };
                Change::Returned.into()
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
        if let Screen::Start(start) = &mut self.screen {
            start.looks_again();
        }
        Change::Moved.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn stop(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            Screen::Record { is_read, .. } => *is_read = true,
            Screen::Start(start) => start.knows_nothing(true, around),
            Screen::Dolphin => self.stage.is_over(),
            _ => self.rows.is_over(Some(ProblemCode::Failed)),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::First | Screen::Tabs => {
                self.tab.source().and_then(|source| self.rows.work(self.shared.rows(), source, self.selected()))
            }
            Screen::Dolphin => self.stage.work().map(Work::Play),
            Screen::Menu { style } => {
                let seen = menu::seen(*style, self.on_menu, self.turn);
                self.rows.work_to_see(self.shared.rows(), rows::Source::List(List::Menu), seen, self.row_near())
            }
            Screen::Start(start) if start.wants_things() => Some(Work::Things),
            Screen::Record { is_read: false, .. } => Some(Work::Record),
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Rows { from, .. } | Work::Files(Part { from, .. }) => {
                self.rows.begins(*from);
                if self.shared.rows().is_none() {
                    self.shared = Shared::default();
                }
            }
            Work::Play(_) => {
                self.rows = Rows::default();
                self.shared = Shared::Next(NextPicture::new());
            }
            Work::Record => {
                self.rows = Rows::default();
                self.shared = Shared::Record(Record::default());
            }
            Work::Things => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        let is_of_tabs = matches!(work, Work::Rows { .. } | Work::Files(_));
        match told {
            Told::Found(Found::Row { index, target, is_there }) if is_of_tabs => {
                let is_other = self.put_row(index, &target, is_there);
                // What OK acts on is another thing now.
                let has = |screen: &str| around.has(screen);
                let selected = match self.screen {
                    Screen::Menu { .. } => self.row_on_menu(&has),
                    _ => Some(self.selected()),
                };
                if is_other && selected == Some(index) { Change::Moved.into() } else { Change::Stay.into() }
            }
            Told::Found(Found::Count(count)) if is_of_tabs => {
                let had = self.rows.count.replace(count);
                self.has_rows(count);
                let selected = &mut self.selected[self.tab as usize];
                *selected = (*selected).min(count.saturating_sub(1));
                if had == Some(count) { Change::Stay.into() } else { Change::Moved.into() }
            }
            Told::Found(Found::Piece(piece)) => {
                if let Shared::Next(next) = &mut self.shared {
                    self.stage.hear(piece, next);
                }
                Change::Stay.into()
            }
            Told::Found(Found::Things(has_some)) => {
                if let Screen::Start(start) = &mut self.screen {
                    start.knows(has_some);
                }
                Change::Moved.into()
            }
            Told::Found(Found::Fact(fact, value)) => {
                if let Shared::Record(record) = &mut self.shared {
                    record.put(fact, value);
                }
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
            Told::Over(ending) => {
                match &mut self.screen {
                    _ if matches!(work, Work::Play(_)) => self.stage.is_over(),
                    Screen::Record { is_read, .. } => *is_read = true,
                    Screen::Start(start) if ending != Ending::Done => {
                        start.knows_nothing(ending != Ending::Failed(ProblemCode::NoCard), around);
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
        let target = if self.is_about_one() { None } else { self.about.take() };
        match (with, target) {
            (Returned::NotOpened(ProblemCode::TooManyOpen), Some(target)) => self.fail(target, Why::TooMany),
            (Returned::NotOpened(_), Some(target)) => self.fail(target, Why::NotHere),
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
        let gone = Target::Thing(Line::of("/ext/subghz/Garagem.sub"));
        let about = |screen| Self { about: Some(gone.clone()), ..Self::on(screen) };
        Stage::scenes(&mut |words, stage| give(words, Self { stage, ..Self::on(Screen::Dolphin) }));
        Self::menu_scenes(give);
        give("", Self::on(Screen::Arrows));
        give("", Self::on(Screen::Clock { from }));
        give("", Self::on(Screen::Passport { from, shows_all: false }));
        give("all-points", Self::on(Screen::Passport { from, shows_all: true }));
        give("", Self::on(Screen::Level { from }));
        give("", Self::on(Screen::NoPasscode { from }));
        give("", about(Screen::Gone { from, list: List::Favorites }));
        give("", about(Screen::Removed { from, list: List::Favorites, row: 0 }));
        for (words, why) in [("too-many", Why::TooMany), ("not-here", Why::NotHere), ("not-saved", Why::NotSaved)] {
            give(words, about(Screen::Problem { from, why }));
        }
        Start::scenes(&mut |start| give("", Self::on(Screen::Start(start))));
        let read = || Screen::Record { is_read: true, scroll: Scroll::default() };
        give("", Self { shared: Shared::Record(Record::made_up()), ..Self::on(read()) });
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
