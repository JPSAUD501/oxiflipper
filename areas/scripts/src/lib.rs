// SPDX-License-Identifier: GPL-3.0-only

//! The scripts that a person puts on the device: which one, what it can do, how it goes, and the screens that it makes.
//! Back never reaches a script. It pauses it, so there is always a way out.
//!
//! It is begun and not finished, so the device does not show it yet. The [engine] runs what needs no driver, and nothing
//! gives it its memory in the firmware.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{
    Action, Alphabet, Content, Detail, Details, Fact, Icon, Key, Keyboard, Label, Line, List, Message, Name, Page,
    Picture, Progress, Reading, Row, Scroll, Text, Touch, View as Picturing, leap, step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, Both, CardTrouble, Change, Errand, Kinds, Route, Shown, Sight, Spot, Stays, Step, Target, Thing, options,
    words::common,
};

mod area;
mod bodies;
pub mod engine;
mod running;
mod scenes;
mod view;
mod words;
mod work;

use bodies::{Entries, Lines, Tried, Window};
use view::{Done, View};
use words::reason;
use work::Way;
pub use work::{
    Act, Checked, END, Fits, Found, ListOf, ListRow, Listed, Press, Refusal, Run, Said, Screen as Made, Shows, Side,
    Sort, Spot as Place, Use, Uses, Work, Wrong,
};

options! {
    pub struct Options {
        /// The path of the one that ran last, which is the first one of the list.
        pub last: Text<96> = Text::EMPTY => words::LAST,
    }
}

/// A folder that has scripts, and how the names of its files end.
type Of = (&'static str, &'static [&'static str]);

const TYPES: Of = ("/ext/badusb", &[".txt"]);
const PROGRAMS: Of = ("/ext/apps/Scripts", &[".js", ".ts"]);

#[derive(Stays)]
pub struct Scripts {
    screen: Screen,
    from: From,
    /// The folder of the list, inside of the two that have scripts, and the row that the person left it on.
    folder: Way,
    row: usize,
    /// The script that all of this is about. In the list it is the first one.
    run: Run,
    /// How much of its file was read, of 100, while that takes long.
    read: Option<u8>,
    /// What the script hears of when it goes on.
    waiting: Said,
    /// The script listens to "Screen before".
    hears_back: bool,
    /// The path of the one that ran last.
    last: Way,
    body: Body,
}

/// Where Back goes from a script.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum From {
    List,
    Manage,
    /// To whoever opened it.
    Outside,
}

#[derive(Stays)]
enum Screen {
    List {
        selected: usize,
        first: First,
        /// It is read, or this is why not.
        state: Option<Result<(), ProblemCode>>,
    },
    Item {
        selected: usize,
    },
    /// Another file is made with the same in it.
    Copies,
    /// Its text, before it runs.
    Script,
    /// Another one is paused.
    Waits {
        other: Line,
        is_ending: bool,
    },
    DoesNotFit(work::Fits),
    FitDetails(work::Fits, Scroll),
    /// The script wants a file, and the list of files only opens with a key.
    Picks {
        folder: Line,
        files: Text<32>,
    },
    /// It runs, and what is seen is what it shows.
    Running,
    Paused {
        selected: usize,
        is_ending: bool,
    },
    Ended {
        line: Option<u32>,
        has_printed: bool,
    },
    Failed,
    Details(Scroll),
    /// What a script that failed had printed.
    Printed,
    /// Its text, at the line that was wrong.
    LineOf,
    /// The lines that were tried, under one for another.
    Lines {
        selected: usize,
    },
    Try,
    /// The line, before it runs: it sends, or the ones before it said that they do.
    TrySends(Scroll),
    Tried {
        is_over: bool,
    },
    /// It does not open.
    Problem(Why),
}

/// Why it does not open.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Why {
    /// It goes on where it was paused, and its file is another one.
    PlaceChanged,
    NoPlace,
    Gone,
    TooManyOpen,
    Unknown,
}

impl Why {
    const fn words(self) -> Both {
        match self {
            Self::PlaceChanged => words::PLACE_CHANGED,
            Self::NoPlace => words::NO_PLACE,
            Self::Gone => words::GONE,
            Self::TooManyOpen => common::TOO_MANY,
            Self::Unknown => Both("", ""),
        }
    }
}

/// What is over the scripts of the folder.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum First {
    Nothing,
    Ran,
    Paused,
}

#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put them in")]
enum Body {
    Nothing,
    Entries(Entries),
    Text(Window),
    View(View),
    /// What was typed in "Try code", and before.
    Typing(Keyboard, Lines),
    Lines(Lines),
    Tried(Tried),
    /// Why it stopped, and what is read about that.
    Report(Wrong, Option<Window>),
}

/// A row of ours under the scripts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ours {
    Find,
    Try,
    Manage,
    Options,
}

const OURS: [(Ours, Both); 4] = [
    (Ours::Find, words::FIND),
    (Ours::Try, words::TRY),
    (Ours::Manage, words::MANAGE),
    (Ours::Options, words::OPTIONS),
];

/// With more rows than this nobody goes through all of them.
const MANY: usize = 20;

/// Whether this device has a screen.
type Has<'a> = &'a dyn Fn(&str) -> bool;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemRow {
    Open,
    /// The one that types it, for this script only.
    Keyboard,
    Copy,
    Rename,
    Favorite,
    /// Among the favorites.
    Move,
    MoveTo,
    Details,
    Delete,
}

const ITEM: [(ItemRow, Both); 9] = [
    (ItemRow::Open, common::OPEN),
    (ItemRow::Keyboard, words::KEYBOARD),
    (ItemRow::Copy, words::COPY),
    (ItemRow::Rename, words::RENAME),
    (ItemRow::Favorite, words::FAVORITE),
    (ItemRow::Move, words::MOVE),
    (ItemRow::MoveTo, words::MOVE_TO),
    (ItemRow::Details, common::DETAILS),
    (ItemRow::Delete, words::DELETE),
];

/// Screens of other areas.
const REPAIR: &str = "update.repair";
const KEYBOARD: &str = "badusb.layout";
const FAVORITES: &str = "home.edit.favorites";

/// The name of a file without its folders.
fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The types of a library are in a file that ends like a script, and nothing in it runs.
const ONLY_TYPES: &str = ".d.ts";

fn is(path: &str, (_, ends): Of) -> bool {
    let ends_with = |end: &str| {
        let at = path.len().saturating_sub(end.len());
        path.as_bytes().get(at..).is_some_and(|last| last.eq_ignore_ascii_case(end.as_bytes()))
    };
    ends.iter().any(|end| ends_with(end)) && !ends_with(ONLY_TYPES)
}

/// What a row of the list is.
enum Entry<'a> {
    First,
    Script(&'a str, Sort),
    /// There is more than there is room for.
    NotAll,
    Ours(Ours, Both),
}

impl Default for Scripts {
    fn default() -> Self {
        Self::new(Self::list(0), From::Outside, Line::default(), Body::Nothing)
    }
}

impl Scripts {
    fn new(screen: Screen, from: From, path: Line, body: Body) -> Self {
        let run = Run {
            path,
            turn: 0,
            is_new: true,
            is_sure: false,
            uses: Uses::default(),
            said: Said::default(),
            typed: Line::default(),
            look: 0,
        };
        let (folder, last) = (Way::default(), Way::default());
        Self { screen, from, folder, row: 0, run, read: None, waiting: Said::default(), hears_back: false, last, body }
    }

    const fn list(selected: usize) -> Screen {
        Screen::List { selected, first: First::Nothing, state: None }
    }

    /// The list of a folder, which is read again.
    fn open_list(&mut self, from: From, folder: Way, selected: usize) {
        (self.from, self.folder, self.row) = (from, folder, selected);
        (self.screen, self.body) = (Self::list(selected), Body::Entries(Entries::new()));
    }

    /// The page of a script, which is read again.
    fn open_script(&mut self, path: Line) {
        self.run = Run { path, is_new: true, is_sure: false, uses: Uses::default(), ..self.run.clone() };
        (self.screen, self.body) = (Screen::Script, Body::Text(Window::new()));
    }

    /// The keyboard for a line, with one that was there before or with nothing.
    fn open_try(&mut self, line: &str) -> Step {
        let empty = Keyboard::new(Alphabet::Exact, 64);
        self.screen = Screen::Try;
        self.body = Body::Typing(empty.clone().with_text(line).unwrap_or(empty), self.take_lines());
        Change::Opened.into()
    }

    fn take_lines(&mut self) -> Lines {
        match core::mem::replace(&mut self.body, Body::Nothing) {
            Body::Typing(_, lines) | Body::Tried(Tried { lines, .. }) | Body::Lines(lines) => lines,
            _ => Lines::default(),
        }
    }

    /// Back from a line. The first time there is nothing to go to.
    fn open_lines(&mut self) -> Step {
        let lines = self.take_lines();
        if lines.all().next().is_none() {
            return self.leave();
        }
        (self.screen, self.body) = (Screen::Lines { selected: 0 }, Body::Lines(lines));
        Change::Returned.into()
    }

    /// The line was typed. One that sends says so before, and so do the ones after it, which have what it got.
    fn try_line(&mut self) -> Step {
        let mut lines = self.take_lines();
        lines.push(self.run.typed.as_str());
        self.body = Body::Lines(lines);
        self.run.uses = engine::uses_of(self.run.typed.as_str(), self.run.uses);
        if self.run.uses.need_yes() {
            self.screen = Screen::TrySends(Scroll::default());
            return Change::Opened.into();
        }
        self.run_line()
    }

    fn run_line(&mut self) -> Step {
        self.run.turn = self.run.turn.wrapping_add(1);
        self.screen = Screen::Tried { is_over: false };
        self.body = Body::Tried(Tried { window: Window::end(), lines: self.take_lines(), wrong: None });
        Change::Opened.into()
    }

    /// Runs the script from its start, or goes on where it is.
    fn run(&mut self, is_new: bool) -> Step {
        self.run.turn = self.run.turn.wrapping_add(1);
        self.run.is_new = is_new;
        // What was picked or asked for while it stood is for this turn.
        self.run.said = core::mem::take(&mut self.waiting);
        (self.screen, self.read) = (Screen::Running, None);
        self.hears_back &= !is_new;
        if is_new || !matches!(self.body, Body::View(_)) {
            self.body = Body::View(View::new(printed()));
        }
        Change::Opened.into()
    }

    /// The script hears of this.
    fn say(&mut self, act: Act) -> Step {
        self.run.said.push(act);
        Change::Moved.into()
    }

    /// Back from a script to where it was opened.
    fn leave(&mut self) -> Step {
        if self.from == From::Outside {
            return Step::Leave;
        }
        self.open_list(self.from, self.folder.clone(), self.row);
        Change::Returned.into()
    }

    /// Back from what came of a run.
    fn back_to_script(&mut self) -> Step {
        self.open_script(self.run.path.clone());
        Change::Returned.into()
    }

    fn fail(&mut self, code: ProblemCode) -> Step {
        if let Some(trouble) = trouble(code) {
            // A script never runs because a card went in: its page is what is there then.
            if matches!(self.screen, Screen::Running) {
                self.open_script(self.run.path.clone());
            }
            return trouble;
        }
        let is_going_on = matches!(self.screen, Screen::Running) && !self.run.is_new;
        let why = match code {
            ProblemCode::Changed if is_going_on => Why::PlaceChanged,
            ProblemCode::NotFound if is_going_on => Why::NoPlace,
            ProblemCode::NotFound => Why::Gone,
            ProblemCode::TooManyOpen => Why::TooManyOpen,
            _ => Why::Unknown,
        };
        (self.screen, self.body) = (Screen::Problem(why), Body::Nothing);
        Change::Opened.into()
    }

    fn is_root(&self) -> bool {
        self.folder.as_str().is_empty()
    }

    /// The rows of ours that are under this list.
    fn ours(&self, first: First, has: Has<'_>) -> impl Iterator<Item = (Ours, Both)> {
        let scripts = self.scripts(first);
        let is_here = self.is_root() && self.from == From::List && scripts > 0;
        let all = [scripts > MANY && has("files.find"), true, true, has("badusb.options")];
        OURS.into_iter().zip(all).filter_map(move |(row, is_there)| (is_here && is_there).then_some(row))
    }

    fn at(&self, first: First, row: usize, has: Has<'_>) -> Option<Entry<'_>> {
        let Body::Entries(entries) = &self.body else { return None };
        let is_first = usize::from(first != First::Nothing);
        if row < is_first {
            return Some(Entry::First);
        }
        let row = row - is_first;
        if let Some((name, sort)) = entries.get(row) {
            return Some(Entry::Script(name, sort));
        }
        let row = row - entries.count();
        if entries.is_cut() && row == 0 {
            return Some(Entry::NotAll);
        }
        let row = row - usize::from(entries.is_cut());
        self.ours(first, has).nth(row).map(|(row, words)| Entry::Ours(row, words))
    }

    /// How many rows are of the card.
    fn scripts(&self, first: First) -> usize {
        let Body::Entries(entries) = &self.body else { return 0 };
        usize::from(first != First::Nothing) + entries.count() + usize::from(entries.is_cut())
    }

    fn rows(&self, first: First, has: Has<'_>) -> usize {
        self.scripts(first) + self.ours(first, has).count()
    }

    /// The folder of the card where most of the scripts of this list are.
    fn main_folder(&self) -> Line {
        let Body::Entries(entries) = &self.body else { return Line::of(PROGRAMS.0) };
        let all = (0..entries.count()).filter_map(|at| entries.get(at)).map(|(_, sort)| sort);
        let (types, programs) = all.fold((0, 0), |(types, programs), sort| match sort {
            Sort::Types => (types + 1, programs),
            Sort::Program => (types, programs + 1),
            Sort::Folder => (types, programs),
        });
        Line::of(if types > programs { TYPES.0 } else { PROGRAMS.0 })
    }

    /// Where a script or a folder of the list is.
    fn path(&self, name: &str, sort: Sort) -> Option<Line> {
        let root = match sort {
            Sort::Types => TYPES.0,
            Sort::Program => PROGRAMS.0,
            Sort::Folder => "",
        };
        let folder = self.folder.as_str();
        let mut path = Line::default();
        for part in [root, folder, name].into_iter().filter(|part| !part.is_empty()) {
            let is_first = path.as_str().is_empty();
            let between = if is_first { "" } else { "/" };
            between.chars().chain(part.chars()).all(|letter| path.push(letter)).then_some(())?;
        }
        Some(path)
    }

    fn touch_list(&mut self, selected: usize, first: First, touch: Touch, is_ok: bool, has: Has<'_>) -> Step {
        let count = self.rows(first, has);
        if !is_ok {
            if let (Screen::List { selected, .. }, Touch::Press(_) | Touch::Repeat(_)) = (&mut self.screen, touch) {
                *selected = leap(*selected, count, touch);
            }
            return Change::Moved.into();
        }
        let selected = within(selected, count);
        self.row = selected;
        let path = match self.at(first, selected, has) {
            Some(Entry::First) => Some(self.run.path.clone()),
            Some(Entry::Script(name, Sort::Folder)) => {
                let path = self.path(name, Sort::Folder);
                let Some(folder) = path.and_then(|path| Way::whole(path.as_str())) else {
                    return self.fail(ProblemCode::TooLong);
                };
                self.open_list(self.from, folder, 0);
                return Change::Opened.into();
            }
            Some(Entry::Script(name, sort)) => self.path(name, sort),
            Some(Entry::Ours(Ours::Find, _)) => {
                return Step::Go(Route::Spot(Spot::new("files.find").about(self.main_folder())));
            }
            Some(Entry::Ours(Ours::Try, _)) => return self.open_try(""),
            Some(Entry::Ours(Ours::Manage, _)) => {
                self.open_list(From::Manage, Way::default(), 0);
                return Change::Opened.into();
            }
            Some(Entry::Ours(Ours::Options, _)) => return Step::Go(Route::to("badusb.options")),
            Some(Entry::NotAll) => return Change::Stay.into(),
            // "Put back" is all that an empty list has.
            None if count == 0 && has(REPAIR) => return Step::Go(Route::to(REPAIR)),
            None => return Change::Stay.into(),
        };
        let Some(path) = path else { return self.fail(ProblemCode::TooLong) };
        if self.from == From::Manage {
            self.run.path = path;
            (self.screen, self.body) = (Screen::Item { selected: 0 }, Body::Nothing);
            return Change::Opened.into();
        }
        self.open(path)
    }

    /// One that types is of another area.
    fn open(&mut self, path: Line) -> Step {
        if !is(path.as_str(), PROGRAMS) {
            return Step::Go(Route::File(path));
        }
        self.open_script(path);
        Change::Opened.into()
    }

    /// The rows of the script that is managed.
    fn item(&self, is_favorite: bool, has: Has<'_>) -> impl Iterator<Item = (ItemRow, Both)> {
        let has_keyboard = is(self.run.path.as_str(), TYPES) && has(KEYBOARD);
        let moves = is_favorite && has(FAVORITES);
        ITEM.into_iter().filter(move |(row, _)| match row {
            ItemRow::Keyboard => has_keyboard,
            ItemRow::Move => moves,
            _ => true,
        })
    }

    fn touch_item(&mut self, selected: usize, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_favorite = around.favorites().row(&Target::Thing(self.run.path.clone())).is_some();
        let has = |screen: &str| around.has(screen);
        let rows = self.item(is_favorite, &has).count();
        let row = self.item(is_favorite, &has).nth(within(selected, rows));
        if !is_ok {
            let (Touch::Press(_) | Touch::Repeat(_)) = touch else { return Change::Stay.into() };
            self.screen = Screen::Item { selected: step(selected, rows, touch) };
            return Change::Moved.into();
        }
        let path = self.run.path.clone();
        let name = Line::of(name_of(path.as_str()));
        let thing = Thing { path: path.clone(), name, parts: Kinds::none() };
        let errand = match row.map_or(ItemRow::Open, |(row, _)| row) {
            ItemRow::Open => return self.open(path),
            ItemRow::Keyboard => return Step::Go(Route::Spot(Spot::new(KEYBOARD).about(path))),
            ItemRow::Copy => {
                self.screen = Screen::Copies;
                return Change::Opened.into();
            }
            ItemRow::Move => return Step::Go(Route::to(FAVORITES)),
            ItemRow::Favorite => {
                let target = Target::Thing(path);
                let favorites = around.favorites();
                let result = match favorites.row(&target) {
                    Some(_) => favorites.remove(&target).map(|_| ()),
                    None => favorites.add(target, None).map(|_| ()),
                };
                return result.map_or_else(|code| self.fail(code), |()| Change::Moved.into());
            }
            ItemRow::Rename => Errand::Name(thing),
            ItemRow::MoveTo => Errand::Place(thing),
            ItemRow::Details => Errand::Details(thing),
            ItemRow::Delete => Errand::Delete(thing),
        };
        Step::Go(Route::Errand(errand))
    }

    fn touch_running(&mut self, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Step {
        let Body::View(view) = &mut self.body else { return Change::Stay.into() };
        if is_ok && view.shows.what == work::Screen::Printed {
            self.screen = Screen::Paused { selected: 0, is_ending: true };
            return Change::Moved.into();
        }
        match view.touch(touch, is_ok, around.settings().turn, around.settings().look.menu, around.now) {
            Done::Nothing => Change::Stay.into(),
            Done::Moved => Change::Moved.into(),
            Done::Act(act) => self.say(act),
            Done::Typed(text) => {
                self.run.typed = text;
                self.say(Act::Typed)
            }
            Done::Leaves => {
                self.screen = Screen::Paused { selected: 0, is_ending: false };
                Change::Opened.into()
            }
        }
    }

    fn show_list(&self, selected: usize, first: First, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let has = |screen: &str| sight.has(screen);
        let open = Action::press(sight.say(common::OPEN));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let icon = |sort| match sort {
                Sort::Types => Icon::Keyboard,
                Sort::Program => Icon::Program,
                Sort::Folder => Icon::Folder,
            };
            match self.at(first, at, &has) {
                Some(Entry::First) => {
                    let path = self.run.path.as_str();
                    let sort = if is(path, PROGRAMS) { Sort::Program } else { Sort::Types };
                    let row = Row::new(Name(stem(name_of(path))), open).icon(icon(sort));
                    let is_paused = first == First::Paused;
                    let paused = Detail::Text(sight.say(words::PAUSED).into());
                    show(if is_paused { row.detail(paused) } else { row });
                }
                Some(Entry::Script(name, sort)) => {
                    let name = if sort == Sort::Folder { name } else { stem(name) };
                    show(Row::new(Name(name), open).icon(icon(sort)));
                }
                Some(Entry::Ours(_, words)) => show(Row::new(sight.say(words), open)),
                Some(Entry::NotAll) | None => show(Row::fact(sight.say(common::NOT_ALL), "")),
            }
        };
        let empty = message(Icon::Program, sight.say(words::NONE_YET), sight.say(words::COPY_THEM));
        let count = self.rows(first, &has);
        let list = List { count, selected: within(selected, count), row: &row, empty: Some(empty) };
        let (name, title) = self.title(sight);
        let action = (count == 0 && has(REPAIR)).then(|| Action::press(sight.say(words::PUT_BACK)));
        to.view(name, &Picturing { action, ..Picturing::new(title, Content::List(list)) });
    }

    /// The name and the title of the screen with the list.
    fn title<'a>(&'a self, sight: &Sight<'_, Options>) -> (&'static str, Label<'a>) {
        let (name, words) = if self.from == From::Manage { ("manage", words::MANAGE) } else { ("", words::SCRIPTS) };
        let folder = Name(name_of(self.folder.as_str()));
        (name, if self.is_root() { sight.say(words).into() } else { folder.into() })
    }

    fn show_item(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let path = &self.run.path;
        let is_favorite = sight.favorites.row(&Target::Thing(path.clone())).is_some();
        let has = |screen: &str| sight.has(screen);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some((row, name)) = self.item(is_favorite, &has).nth(at) else { return };
            let action = Action::press(sight.say(if row == ItemRow::Favorite { common::CHANGE } else { common::OPEN }));
            show(match row {
                ItemRow::Favorite => Row::new(sight.say(name), action).detail(Detail::Switch(is_favorite)),
                // Another file is there after that.
                ItemRow::Copy => Row::new(sight.say(name), Action::press(sight.say(words::COPY)).commits()),
                _ => Row::new(sight.say(name), action),
            });
        };
        let list = List { count: self.item(is_favorite, &has).count(), selected, row: &row, empty: None };
        to.view("item", &Picturing::new(Name(name_of(path.as_str())), Content::Menu(list)));
    }

    fn show_script(&self, window: &Window, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        if !window.is_there {
            return to.view("script", &Picturing::new(title, Content::Loading(sight.say(common::OPENING))));
        }
        if window.is_empty() {
            let message = message(Icon::Program, sight.say(words::NOTHING_IN_IT), sight.say(words::WRITE_IT));
            return to.view("script", &Picturing::new(title, Content::Message(message)));
        }
        let notes = self.notes(sight);
        let page = Page { notes: notes.as_str(), ..window.page(Reading::Words) };
        let action = Some(self.runs(sight.say(words::RUN)));
        to.view("script", &Picturing { action, ..Picturing::new(title, Content::Page(page)) });
    }

    /// What the script does outside of its own screens, over its text. OK is the yes for these.
    fn notes(&self, sight: &Sight<'_, Options>) -> Line {
        let mut notes = Line::default();
        // Who sends is not asked whether it listens.
        let is_plain = |one: &Use| *one != Use::Listening || !self.run.uses.have(Use::Radio);
        let uses = Use::ALL.into_iter().filter(|one| self.run.uses.have(*one)).filter(is_plain);
        // Nothing that needs a yes is left out.
        for (one, at) in uses.zip(0..).filter(|(one, at)| *at < 3 || one.needs_yes()) {
            let between = if at == 0 { "" } else { "\n" };
            let words = between.chars().chain(sight.say(words::can(one)).chars());
            words.for_each(|letter| _ = notes.push(letter));
        }
        notes
    }

    /// A key that makes the script run.
    fn runs<'a>(&self, words: &'a str) -> Action<'a> {
        let action = Action::press(words).commits();
        if self.run.uses.need_yes() { action.sends() } else { action }
    }

    fn show_ending(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        to.view("ending", &Picturing::new(title, Content::Loading(sight.say(words::ENDING))));
    }

    fn show_paused(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        let go_on = self.runs(sight.say(words::GO_ON));
        let end = Action::press(sight.say(words::END)).commits();
        if !self.hears_back {
            let message = message(Icon::Stop, sight.say(words::PAUSED), sight.say(words::PLACE_KEPT));
            let view = Picturing::new(title, Content::Message(message));
            return to.view("paused", &Picturing { action: Some(end), right: Some(go_on), ..view });
        }
        let before = self.runs(sight.say(words::CHOOSE));
        let rows = [
            Row::new(sight.say(words::BEFORE), before),
            Row::new(sight.say(words::GO_ON), before),
            Row::new(sight.say(words::END), end),
        ];
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| show(rows[within(at, rows.len())]);
        let list = List { count: rows.len(), selected, row: &row, empty: None };
        to.view("paused", &Picturing::new(title, Content::Menu(list)));
    }

    fn show_ended(&self, line: Option<u32>, has_printed: bool, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let (name, heading) = if line.is_some() { ("stopped", words::STOPPED) } else { ("done", words::FINISHED) };
        let close = Some(Action::press(sight.say(common::CLOSE)));
        match &self.body {
            Body::Text(window) if has_printed && window.is_there => {
                let page = window.page(Reading::Columns);
                let view = Picturing::new(sight.say(heading), Content::Page(page));
                to.view(name, &Picturing { action: close, ..view });
            }
            _ => {
                let at = at_line(line, sight);
                let body = if line.is_some() { at.as_str() } else { sight.say(words::TO_THE_END) };
                let icon = if line.is_some() { Picture::Icon(Icon::Stop) } else { Picture::Dolphin };
                let message = Message { picture: icon, heading: sight.say(heading), body, progress: None };
                let title = Name(name_of(self.run.path.as_str()));
                let action = close.filter(|_| line.is_none());
                to.view(name, &Picturing { action, ..Picturing::new(title, Content::Message(message)) });
            }
        }
    }

    fn show_report(&self, wrong: &Wrong, window: Option<&Window>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        let Wrong { why, about, at, callers, line, is_early, room, has_printed } = wrong;
        let reason = reason(*why, about.as_str(), sight.language());
        match (&self.screen, window) {
            (Screen::LineOf, window) => {
                let title = Line::from_format(format_args!("{} {}", sight.say(words::LINE), line));
                let mark = Some(self.run.look as usize);
                let content = match window.filter(|window| window.is_there) {
                    Some(window) => Content::Page(Page { mark, ..window.page(Reading::Words) }),
                    None => Content::Loading(sight.say(common::OPENING)),
                };
                to.view("line", &Picturing::new(title.as_str(), content));
            }
            (Screen::Printed, Some(window)) => {
                to.view("failed.printed", &Picturing::new(title, Content::Page(window.page(Reading::Columns))));
            }
            (Screen::Details(scroll), _) => {
                let place = |spot: &Place| {
                    let of = sight.say(Both("in", "em"));
                    Line::from_format(format_args!("{} {of} {}", spot.line, spot.file.as_str()))
                };
                let count_of = callers.iter().take_while(|caller| caller.line > 0).count();
                let line = place(at);
                let callers = callers.each_ref().map(place);
                let left = Line::from_format(format_args!("{room} bytes"));
                let mut facts = [Fact::new("", ""); 5 + Wrong::CALLERS];
                let mut count = 0;
                let mut add = |name, value| {
                    facts[count] = Fact::new(sight.say(name), value);
                    count += 1;
                };
                add(words::REASON, reason.as_str());
                if !about.as_str().is_empty() {
                    add(words::ABOUT, about.as_str());
                }
                if let Some(kind) = words::given(*why) {
                    add(words::GIVEN, sight.say(words::kind(kind)));
                }
                add(words::LINE, line.as_str());
                callers[..count_of].iter().for_each(|caller| add(words::CALLED_FROM, caller.as_str()));
                add(words::MEMORY_LEFT, left.as_str());
                let details = Details { facts: &facts[..count], scroll };
                let action = has_printed.then(|| Action::press(sight.say(words::PRINTED)));
                to.view("failed.details", &Picturing { action, ..Picturing::new(title, Content::Details(details)) });
            }
            _ => {
                let heading = match (*line, is_early) {
                    (0, _) => Line::of(sight.say(words::COULD_NOT_START)),
                    (line, true) => match sight.say(Both("", "Erro na linha")) {
                        "" => Line::from_format(format_args!("Line {line} is wrong")),
                        words => Line::from_format(format_args!("{words} {line}")),
                    },
                    (line, false) => {
                        let words = sight.say(Both("Stopped at line", "Parou na linha"));
                        Line::from_format(format_args!("{words} {line}"))
                    }
                };
                let message = message(Icon::Warning, heading.as_str(), reason.as_str());
                let action = (*line > 0).then(|| Action::press(sight.say(words::SEE_LINE)));
                let more = Some(sight.say(common::DETAILS));
                to.view("failed", &Picturing { action, more, ..Picturing::new(title, Content::Message(message)) });
            }
        }
    }

    /// Something that a script did not have to say before.
    fn hear_running(&mut self, found: Found) -> Step {
        self.read = None;
        match found {
            Found::Shows(shows) => {
                let Body::View(view) = &mut self.body else { return Change::Stay.into() };
                if view.change(shows) { Change::Stay } else { Change::Opened }.into()
            }
            Found::HearsBack => {
                self.hears_back = true;
                Change::Stay.into()
            }
            Found::DoesNotFit(fits) => {
                self.screen = Screen::DoesNotFit(fits);
                Change::Opened.into()
            }
            Found::Picks { folder, files } => {
                self.screen = Screen::Picks { folder, files };
                Change::Opened.into()
            }
            // It is the one that a program asked for, or another one.
            Found::Paused { path, hears_back } => self.waits(path, hears_back),
            Found::Ended { line, has_printed } => self.end_with((line > 0).then_some(line), has_printed),
            Found::Wrong(wrong) => {
                (self.screen, self.body) = (Screen::Failed, Body::Report(wrong, None));
                Change::Opened.into()
            }
            found => {
                if let Body::View(view) = &mut self.body {
                    view.take(found);
                }
                Change::Stay.into()
            }
        }
    }

    /// A script is paused, and it is this one or it has to end before.
    fn waits(&mut self, other: Line, hears_back: bool) -> Step {
        (self.body, self.hears_back) = (Body::Nothing, hears_back);
        self.screen = if other == self.run.path {
            Screen::Paused { selected: 0, is_ending: false }
        } else {
            Screen::Waits { other, is_ending: false }
        };
        Change::Opened.into()
    }

    fn end_with(&mut self, line: Option<u32>, has_printed: bool) -> Step {
        self.screen = Screen::Ended { line, has_printed };
        self.body = if has_printed { Body::Text(Window::end()) } else { Body::Nothing };
        Change::Opened.into()
    }
}

/// What every area says when it is the card that does not let it.
fn trouble(code: ProblemCode) -> Option<Step> {
    CardTrouble::of(code).map(|trouble| Step::Card(trouble.saying(words::KEPT_ON_IT)))
}

/// The first screen of a script, where nothing is yet.
fn printed() -> work::Shows {
    work::Shows { view: 0, title: Text::default(), what: work::Screen::Printed }
}

/// The name of a script as a person says it.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn at_line(line: Option<u32>, sight: &Sight<'_, Options>) -> Line {
    let words = sight.say(Both("At line", "Na linha"));
    line.filter(|line| *line > 0).map_or(Line::default(), |line| Line::from_format(format_args!("{words} {line}")))
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}
