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
mod shared;
mod start;
mod tabs;
mod words;
mod work;

use oxiflipper_design::{
    Action, Content, Cue, Details, Face, Icon, Key, Label, Line, Message, Name, Picture, Portrait, Progress,
    Scroll, Signal, Style, Text, Touch, Turn, View, system::cross, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Action as Does, List, Place, find, label};
use oxiflipper_ui::{
    Area, Around, Arrow, At, Backdrop, Beside, Card, CardProblem, CardTrouble, Change, Dolphin, End, Ending, Entry,
    Language, Mood, Nature, NoOptions, Returned, Route, Says, SdCard, Settings, Shown, Sight, Spot, Stays, Step,
    Target, Title, To, Told, Wish,
    settings::{HomeRows, OpensOn},
};

use dolphin::Stage;
use edit::{Editor, Page, What};
use fresh::Fresh;
use oxiflipper_animations::Picture as NextPicture;
use record::Record;
use rows::{Rows, Source};
use shared::Shared;
use start::Start;
use tabs::Tab;
use words::*;
use work::Waits;

pub use agent::{Known, Lists, answer, read};
pub use crashes::name_at as crash_name;
pub use dolphin::SAYS_FOR;
pub use gifts::gift;
pub use guests::{
    ALARM, BATTERY_EMPTY, BATTERY_LOW, BIRTHDAY, CRASH, Crash, FIRST, NO_KEYS, Notice, OTHER_VERSION, crash,
};
pub use news::{Changed, News};
pub use record::Fact;
pub use work::{Edge, Found, Part, Shelf, Work, run};

/// Without a key for so long, in milliseconds, the row is the one that the person wanted.
const RESTS: u32 = 2_000;
/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;
/// How long it can be taken back that something left a list, in milliseconds.
const CAN_UNDO: u32 = 4_000;
/// How long what comes by itself waits for somebody to be there before the device turns off.
const HOUR: u32 = 3_600_000;

const ALARM_PAGE: &str = "settings.alarms";
const CLOCK_PAGE: &str = "settings.clock";
const CARD_PAGE: &str = "settings.card";
const DOLPHIN_PAGE: &str = "settings.dolphin";
const REPAIR_PAGE: &str = "update.repair";
const MENUS_PAGE: &str = "look.menus";
/// How long a menu waits for the person who only wanted to see it, in milliseconds.
const TRIED_FOR: u32 = 60_000;
const TURN_OFF_PAGE: &str = "settings.battery.off";

#[derive(Stays)]
pub struct Home {
    screen: Screen,
    tab: Tab,
    /// Of each tab, so that each is as the person left it.
    selected: [usize; Tab::ALL.len()],
    /// The person went to another row, and the settings do not have it yet.
    has_moved: bool,
    /// Of the tab that is on.
    rows: Rows,
    shared: Shared,
    /// What was read or heard and is not saved yet.
    waits: Waits,
    /// Where the person is on the pages that put these lists together.
    editor: Editor,
    /// What the person opened from here, until it is known whether it opened. On a screen about one thing it is that one,
    /// and nothing opens from there. While the [rows are sought](Rows::seeks) it is the one to go to.
    about: Option<Target>,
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
    /// Since when nothing was done in a menu that the person only wants to see. Back goes to the list of the styles then.
    tried: Option<u32>,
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
    },
    Edit(Page),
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
    NotSaved(ProblemCode, Again),
    /// The list that is being put together.
    Full,
    /// The file has more rows than there is room for, so it is only read.
    TooLong,
}

/// What did not reach a list, to do it once more.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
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
            has_moved: false,
            rows: Rows::default(),
            shared: Shared::default(),
            waits: Waits::default(),
            editor: Editor::FIRST,
            about: None,
            stage: Stage::new(),
            on_menu: 0,
            tabs_from: None,
            came: None,
            turn: Turn::Landscape,
            sweeps: false,
            tried: None,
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
            self.tab = tab;
            self.forget_rows();
        }
    }

    fn forget_rows(&mut self) {
        self.rows = Rows::default();
        self.shared.forget_rows();
    }

    /// The row of the list where the person is.
    fn near(&self) -> usize {
        match &self.screen {
            Screen::Menu { .. } => self.row_near(),
            Screen::Edit(page) => self.edited(page).map_or(0, |(_, row)| row),
            _ => self.selected(),
        }
    }

    /// The file that the rows are read for, until it is known where it is.
    fn sought(&self) -> Option<&Target> {
        self.about.as_ref().filter(|_| self.rows.seeks)
    }

    fn put_row(&mut self, index: usize, target: &Target, is_there: bool) -> bool {
        let near = self.near();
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
            Under::Editor => self.screen = Screen::Edit(Page::Rows),
            Under::Menu(style) => self.open_menu(style),
        }
        Change::Returned.into()
    }

    /// To the end of the way. The first time it says what is new there.
    fn end_of_way(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        self.keeps_rows(around);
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

    /// As if the device had just started, on this screen. Only the dolphin goes on where it stood.
    fn begin_on(&mut self, screen: Screen) {
        (self.screen, self.tab, self.selected) = (screen, Tab::Favorites, [0; Tab::ALL.len()]);
        self.forget_rows();
        self.waits = Waits::default();
        self.editor = Editor::FIRST;
        (self.about, self.on_menu, self.tabs_from, self.came, self.sweeps) = (None, 0, None, None, false);
        self.has_moved = false;
        self.stage.try_again();
    }

    /// The rows where the person was before this start.
    fn brings_rows(&mut self, rows: HomeRows) {
        let [read, favorites, remotes, cards, more, on_menu] = rows.get();
        self.selected = [read, favorites, remotes, cards, more];
        self.on_menu = on_menu;
    }

    /// They are kept once the person rests or goes on from here, and not at each key, because the flash wears out.
    fn keeps_rows(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        self.has_moved = false;
        let [read, favorites, remotes, cards, more] = self.selected;
        let rows = HomeRows::new([read, favorites, remotes, cards, more, self.on_menu]);
        if around.settings().home_rows != rows {
            around.change_device().home_rows = rows;
        }
    }

    /// The first screen, once it is known which one that is, and what goes by the settings on any of them.
    fn begin(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if matches!(self.screen, Screen::First) {
            self.brings_rows(around.settings().home_rows);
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
        self.goes_about(target, Screen::Problem { from, why })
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
            None if code == ProblemCode::TooLong => self.fail(target, Why::TooLong),
            None => self.fail(target, Why::NotSaved(code, again)),
        }
    }

    fn does_again(&mut self, again: Again, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let under = self.under();
        match again {
            Again::Removes { list } => self.remove(under, list, around),
            Again::PutsBack { list, row } => self.put_back(under, list, row, around),
            Again::Takes => {
                let target = self.about.clone();
                self.takes(target, around)
            }
            Again::Drops { from, at } => {
                let Some(target) = self.about.clone() else { return self.back_to(under) };
                self.drops(&target, from, at, around)
            }
            Again::Resets => self.resets(around),
        }
    }

    /// Opens what a favorite, a row of the menu or an arrow leads to.
    fn lead(&mut self, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.keeps_rows(around);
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
        self.about = Some(target.clone());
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
            self.about = Some(target.clone());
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
            _ => return Change::Stay.into(),
        };
        self.stage.press(key, around.now);
        // The dolphin says so on the screen.
        if (key, is_held) == (Key::Right, false) {
            if around.home().dolphin.go_up() {
                return self.goes(Screen::Level { from: Under::Dolphin });
            }
            if let Some(page) = self.stage.leads().filter(|page| around.has(page)) {
                self.about = find(page).map(Place::target);
                return Step::Go(Route::to(page));
            }
        }
        match around.home().arrows.get(Arrow { key, is_held }).cloned() {
            Some(target) => self.lead(&target, around),
            None => Change::Stay.into(),
        }
    }

    fn remove(&mut self, from: Under, list: List, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(from) };
        let removed = Self::list_of(list, around).remove(&target);
        self.rows.read_again();
        match removed {
            Ok(Some(row)) => self.goes_about(target, Screen::Removed { from, list, row }),
            Ok(None) => self.back_to(from),
            Err(code) => self.not_saved(target, code, Again::Removes { list }, around),
        }
    }

    fn put_back(&mut self, from: Under, list: List, row: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(from) };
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
            body: if is_out { sight.say(CARD_MISSING) } else { body.as_str() },
            progress: percent.filter(|_| !is_out).map(Progress::Paused),
        };
        let name = sight.condition().map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let does = if is_ready { GO_UP } else { GROWTH };
        let more = sight.has(DOLPHIN_PAGE).then(|| sight.say(SETTINGS));
        let view = View::new(Name(name.unwrap_or("Oxiflipper")), Content::Message(message));
        to.view("passport", &View { action: Some(Action::press(sight.say(does))), more, ..view });
    }

    /// The name of what the screen is about. It is ours for a place.
    fn name_of(&self, language: Language) -> Label<'_> {
        self.about.as_ref().map_or(Name("").into(), |target| label(target, language))
    }

    fn show_problem(&self, why: Why, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (heading, body, does) = match why {
            Why::TooMany => (TOO_MANY, GO_BACK_A_FEW, None),
            Why::NotHere => (DOES_NOT_OPEN, NOT_MADE, None),
            Why::NotSaved(ProblemCode::Busy, _) => (NOT_SAVED, STILL_SAVING, Some(TRY_AGAIN)),
            Why::NotSaved(..) => (NOT_SAVED, LIST_CHANGED, Some(TRY_AGAIN)),
            Why::Full if self.editor.what == What::List(List::Menu) => (MENU_FULL, TAKE_ONE_OUT, Some(CHOOSE)),
            Why::Full => (FAVORITES_FULL, TAKE_ONE_OUT, Some(CHOOSE)),
            Why::TooLong => (OVER_200, SHORTEN_IT, None),
        };
        let (heading, body) = (sight.say(heading), sight.say(body));
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let action = does.map(|words| Action::press(sight.say(words)));
        to.view("problem", &View { action, ..View::new(self.name_of(sight.language()), Content::Message(message)) });
    }
}

/// Where a file or a folder was. Most of the time it was moved, and is not far.
fn folder_of(target: Option<&Target>) -> Option<Line> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target? else { return None };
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
            Entry { name: "start.greeting", words: INTRO.both() },
            Entry { name: "edit.favorites", words: What::List(List::Favorites).title().both() },
            Entry { name: "edit.menu", words: What::List(List::Menu).title().both() },
            Entry { name: "edit.arrows", words: What::Arrows.title().both() },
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
        let To::Screen(At { entry, about, row }) = to else { return None };
        let from = Under::Tabs;
        let mut tab = Tab::Favorites;
        let mut edits = None;
        let is_tried = (entry, about) == ("more", "look");
        let screen = match entry {
            "" => Screen::First,
            "dolphin" => Screen::Dolphin,
            // For who is choosing a style: see `tried`.
            _ if is_tried => {
                tab = Tab::More;
                menu::style(around.settings().look.menu).map_or(Screen::Tabs, |style| Screen::Menu { style })
            }
            "clock" => Screen::Clock { from },
            "passport" => Screen::Passport { from },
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
        if let Screen::Menu { style } = self.screen {
            self.open_menu(style);
        }
        self.tried = is_tried.then_some(around.now);
        self.brings_rows(around.settings().home_rows);
        match edits {
            Some(what) => {
                self.edits(what, Page::Rows);
                self.editor.row = self.row_to_edit(row, around);
            }
            None if matches!(self.screen, Screen::Tabs) => {
                self.selected[tab as usize] = row.unwrap_or(self.selected[tab as usize]);
                // Whoever saved something leads here to it.
                if let Some(path) = Line::whole(about).filter(|_| !about.is_empty() && !is_tried) {
                    self.about = Some(Target::Thing(path));
                    self.rows.seeks = true;
                }
            }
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
            Screen::Removed { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(CAN_UNDO)), ..Nature::STILL }
            }
            Screen::First | Screen::Tabs | Screen::Menu { .. } if self.has_moved => {
                Nature { end: Some(End::Mark(RESTS)), ..Nature::STILL }
            }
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
            _ if is_first && is_first_dolphin && !sight.settings.home.knows_arrows => edit::show_arrows(0, to, sight),
            _ if is_first && is_first_dolphin => self.stage.show(to, sight),
            _ if is_first => self.show_tabs(to, sight),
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
            Screen::Gone { .. } => {
                let content = message(Picture::Icon(Icon::Warning), NOT_THERE, MOVED);
                let action = press(REMOVE).map(Action::commits);
                let has_folder = sight.has("files") && folder_of(self.about.as_ref()).is_some();
                let right = if has_folder { press(FILES) } else { None };
                to.view("gone", &View { action, right, ..View::new(self.name_of(sight.language()), content) });
            }
            Screen::Removed { .. } => {
                let content = message(Picture::Icon(Icon::Check), REMOVED, ONLY_THE_ROW);
                to.view("removed", &View { action: press(UNDO), ..View::new(self.name_of(sight.language()), content) });
            }
            Screen::Problem { why, .. } => self.show_problem(*why, to, sight),
            Screen::Edit(page) => self.show_editor(page, to, sight),
            Screen::Start(start) => start.show(to, sight),
            Screen::Fresh(fresh) => fresh.show(self.shared.fresh(), to, sight),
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
        // A key is for what the person sees, so it stays that.
        if matches!(self.screen, Screen::First) {
            self.screen = Screen::Tabs;
        }
        self.came = None;
        let is_back = touch == Touch::Press(Key::Back);
        // Who opened something from the menu, or left it for a while, is not choosing any more.
        let is_trying = self.tried.take().is_some_and(|since| around.now.wrapping_sub(since) < TRIED_FOR);
        if is_trying && is_back && around.has(MENUS_PAGE) {
            return Step::Go(Route::Spot(Spot::new(MENUS_PAGE).about(Line::of("look"))));
        }
        self.tried = (is_trying && !is_ok).then_some(around.now);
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
            Screen::Gone { from, list } if is_ok => {
                let (from, list) = (*from, *list);
                self.remove(from, list, around)
            }
            Screen::Gone { .. } if touch == Touch::Press(Key::Right) && around.has("files") => {
                let Some(folder) = folder_of(self.about.as_ref()) else { return Change::Stay.into() };
                Step::Go(Route::Spot(Spot::new("files").about(folder)))
            }
            Screen::Problem { why: Why::NotSaved(_, again), .. } if is_ok => {
                let again = *again;
                self.does_again(again, around)
            }
            Screen::Problem { why: Why::Full, .. } if is_ok => {
                self.about = None;
                self.goes(Screen::Edit(Page::Rows))
            }
            Screen::Removed { from, list, row } if is_ok => {
                let (from, list, row) = (*from, *list, *row);
                self.put_back(from, list, row, around)
            }
            Screen::Edit(_) => self.touch_editor(touch, is_ok, around),
            Screen::Start(start) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver { reads } => {
                    let is_again = start.is_again();
                    self.begin_on(match (is_again, reads) {
                        (true, true) => Screen::Tabs,
                        (true, false) => Screen::First,
                        (false, _) => Screen::Fresh(Fresh::new(around.settings().language, true)),
                    });
                    self.came = Some(around.now);
                    if reads {
                        self.tab = Tab::Read;
                        self.selected[Tab::Read as usize] = tabs::row_of_cards(around);
                        // The first screen begins on the rows that are kept.
                        self.keeps_rows(around);
                    }
                    self.begin(around);
                    Change::Opened.into()
                }
            },
            Screen::Fresh(fresh) => {
                let next = fresh.touch(touch, is_ok, around);
                self.follow_fresh(next, around)
            }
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
            Screen::Fresh(fresh) => fresh.end(),
            Screen::Start(start) => {
                start.goes_by_itself(around);
                return Change::Opened.into();
            }
            Screen::Removed { from, .. } => {
                let from = *from;
                return self.back_to(from);
            }
            Screen::Level { from } => {
                let from = *from;
                self.screen = Screen::Passport { from };
                return Change::Returned.into();
            }
            Screen::Dolphin => {
                self.stage.end_news(around.now);
                return Change::Keys.into();
            }
            Screen::First | Screen::Tabs | Screen::Menu { .. } => self.keeps_rows(around),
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
                Some(Source::Shelf(shelf)) if let Some(path) = self.sought() => {
                    Some(Work::Files(Part { shelf, from: 0, edge: Edge::From(path.clone()) }))
                }
                Some(source) => self.rows.work(self.shared.rows(), source, self.selected()),
                None => (!self.waits.is_read).then_some(Work::Waits),
            },
            Screen::Edit(page) => {
                let (source, row) = self.edited(page)?;
                self.rows.work(self.shared.rows(), source, row)
            }
            Screen::Dolphin => self.stage.work().map(Work::Play),
            Screen::Menu { style } => {
                let seen = menu::seen(*style, self.on_menu, self.turn);
                self.rows.work_to_see(self.shared.rows(), Source::List(List::Menu), seen, self.row_near())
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
            Work::Fresh(_) | Work::Slide(_) => {
                if self.shared.fresh().is_none() {
                    self.rows = Rows::default();
                    self.shared = Shared::Fresh(fresh::Read::default());
                }
            }
            Work::Things | Work::Waits | Work::Sweep => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        let is_of_tabs = matches!(work, Work::Rows { .. } | Work::Files(_));
        match told {
            Told::Found(Found::Row { index, target, is_there }) if is_of_tabs => {
                if self.sought() == Some(&target) {
                    self.selected[self.tab as usize] = index;
                }
                let is_other = self.put_row(index, &target, is_there);
                let selected = match &self.screen {
                    Screen::Edit(page) => self.edited(page).map(|(_, row)| row),
                    Screen::Menu { .. } => self.row_on_menu(&|screen| around.has(screen)),
                    _ => Some(within(self.selected(), self.rows.count.unwrap_or(usize::MAX))),
                };
                // What OK acts on is another thing now.
                if is_other && Some(index) == selected { Change::Moved.into() } else { Change::Stay.into() }
            }
            Told::Found(Found::Its { index, its }) => {
                if let Some(rows) = self.shared.rows_mut() {
                    rows.put_its(index, &its);
                }
                Change::Stay.into()
            }
            Told::Found(Found::Count(count)) if is_of_tabs => {
                let had = self.rows.count.replace(count);
                self.has_rows(count);
                self.begin(around);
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
                    start.knows(has_some, around);
                }
                Change::Moved.into()
            }
            Told::Found(Found::Waits(waits)) => {
                if self.waits.are(waits) {
                    Change::Moved.into()
                } else {
                    Change::Stay.into()
                }
            }
            Told::Found(Found::Fact(fact, value)) => {
                if let Shared::Record(record) = &mut self.shared {
                    record.put(fact, value);
                }
                Change::Stay.into()
            }
            Told::Over(_) if *work == Work::Sweep => {
                self.sweeps = false;
                Change::Stay.into()
            }
            Told::Found(found)
                if let (Screen::Fresh(fresh), Shared::Fresh(read)) = (&mut self.screen, &mut self.shared) =>
            {
                fresh.finds(&found, read).into()
            }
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
        let target = if self.is_about_one() { None } else { self.about.take() };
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
        let gone = Target::Thing(Line::of("/ext/subghz/Garagem.sub"));
        let about = |screen| Self { about: Some(gone.clone()), ..Self::on(screen) };
        Stage::scenes(&mut |words, stage| give(words, Self { stage, ..Self::on(Screen::Dolphin) }));
        Self::menu_scenes(give);
        give("", Self::on(Screen::Arrows { selected: 0 }));
        give("", Self::on(Screen::Clock { from }));
        give("", Self::on(Screen::Passport { from }));
        give("", Self::on(Screen::Grows { from, scroll: Scroll::default() }));
        give("", Self::on(Screen::Level { from }));
        give("", about(Screen::Gone { from, list: List::Favorites }));
        give("", about(Screen::Removed { from, list: List::Favorites, row: 0 }));
        edit::scenes(give);
        let whys = [
            ("too-many", Why::TooMany),
            ("not-here", Why::NotHere),
            ("not-saved", Why::NotSaved(ProblemCode::Busy, Again::Takes)),
            ("full", Why::Full),
            ("too-long", Why::TooLong),
        ];
        for (words, why) in whys {
            give(words, about(Screen::Problem { from, why }));
        }
        Start::scenes(&mut |start| give("", Self::on(Screen::Start(start))));
        Fresh::scenes(&mut |fresh, read| {
            give("", Self { shared: Shared::Fresh(read), ..Self::on(Screen::Fresh(fresh)) });
        });
        let read = || Screen::Record { is_read: true, scroll: Scroll::default() };
        give("", Self { shared: Shared::Record(Record::made_up()), ..Self::on(read()) });
        give("nothing-kept", Self::on(read()));
    }
}

/// The menus of the other styles have the dolphin before them, as the tabs do for who chose that.
fn begins_with_dolphin(settings: &Settings) -> bool {
    settings.home.opens_on == OpensOn::Dolphin || menu::style(settings.look.menu).is_some()
}
