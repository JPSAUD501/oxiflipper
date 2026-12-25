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
    Picture, Question, Reading, Row, Scroll, Text, Touch, View as Picturing, leap, step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, Both, CardTrouble, Change, Errand, Route, Shown, Sight, Step, Target, Thing, options, words::common,
};

mod area;
mod bodies;
pub mod engine;
mod scenes;
mod view;
mod words;
mod work;

use bodies::{Entries, Window};
use view::{Done, View};
use words::reason;
use work::Way;
pub use work::{
    Act, END, Fits, Found, ListOf, ListRow, Press, Refusal, Run, Said, Screen as Made, Shows, Side, Sort,
    Spot as Place, Use, Uses, Work, Wrong,
};

options! {
    pub struct Options {
        /// The path of the one that ran last, which is the first one of the list.
        pub last: Text<96> = Text::default() => words::LAST,
    }
}

/// The two folders that have scripts, and what each of them has. Whoever teaches the engine another kind of file adds
/// its end here.
pub(crate) const TYPES: (&str, &str) = ("/ext/badusb", ".txt");
pub(crate) const PROGRAMS: (&str, &str) = ("/ext/apps/Scripts", ".js");

pub struct Scripts {
    screen: Screen,
    from: From,
    /// The folder of the list, inside of the two that have scripts, and the row that the person left it on.
    folder: Way,
    row: usize,
    /// The script that all of this is about. In the list it is the first one.
    run: Run,
    uses: Uses,
    /// What the script hears of when it goes on.
    waiting: Said,
    /// The script listens to "Screen before".
    hears_back: bool,
    /// The path of the one that ran last.
    last: Way,
    body: Body,
}

/// Where Back goes from a script.
#[derive(Clone, Copy, PartialEq, Eq)]
enum From {
    List,
    Manage,
    /// To whoever opened it.
    Outside,
}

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
    Try,
    Tried {
        is_over: bool,
    },
    Asks {
        what: Asks,
        thing: Text<64>,
        selected: usize,
    },
    Taken {
        by: Text<32>,
        selected: usize,
    },
    /// It does not open.
    Problem {
        why: Both,
    },
}

/// What a script wants to let out, or to use.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    Signal,
    /// The first one, when the person set that one yes is for all.
    Signals,
    Beacon,
    StaysOn,
    Types,
    Module,
}

/// What is over the scripts of the folder.
#[derive(Clone, Copy, PartialEq, Eq)]
enum First {
    Nothing,
    Ran,
    Paused,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put them in")]
enum Body {
    Nothing,
    Entries(Entries),
    Text(Window),
    View(View),
    Keyboard(Keyboard),
    /// Why it stopped, and what is read about that.
    Report(Wrong, Option<Window>),
}

/// The rows of ours under the scripts.
const OURS: [Both; 3] = [words::TRY, words::MANAGE, words::OPTIONS];

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemRow {
    Open,
    Rename,
    Favorite,
    MoveTo,
    Details,
    Delete,
}

const ITEM: [(ItemRow, Both); 6] = [
    (ItemRow::Open, common::OPEN),
    (ItemRow::Rename, words::RENAME),
    (ItemRow::Favorite, words::FAVORITE),
    (ItemRow::MoveTo, words::MOVE_TO),
    (ItemRow::Details, words::DETAILS),
    (ItemRow::Delete, words::DELETE),
];

/// The name of a file without its folders.
fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn is(path: &str, (_, end): (&str, &str)) -> bool {
    let at = path.len().saturating_sub(end.len());
    path.as_bytes().get(at..).is_some_and(|last| last.eq_ignore_ascii_case(end.as_bytes()))
}

/// What a row of the list is.
enum Entry<'a> {
    First,
    Script(&'a str, Sort),
    /// There is more than there is room for.
    NotAll,
    Ours(usize),
}

impl Scripts {
    fn new(screen: Screen, from: From, path: Line, body: Body) -> Self {
        let run =
            Run { path, turn: 0, is_new: true, is_sure: false, said: Said::default(), typed: Line::default(), look: 0 };
        let (folder, last) = (Way::default(), Way::default());
        Self {
            screen,
            from,
            folder,
            row: 0,
            run,
            uses: Uses::default(),
            waiting: Said::default(),
            hears_back: false,
            last,
            body,
        }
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
        self.run = Run { path, is_new: true, is_sure: false, ..self.run.clone() };
        (self.screen, self.body) = (Screen::Script, Body::Text(Window::new()));
    }

    fn open_try(&mut self) {
        self.screen = Screen::Try;
        self.body = Body::Keyboard(Keyboard::new(Alphabet::Name, 64));
    }

    /// Runs the script from its start, or goes on where it is.
    fn run(&mut self, is_new: bool) -> Step {
        self.run.turn = self.run.turn.wrapping_add(1);
        self.run.is_new = is_new;
        // What was picked or asked for while it stood is for this turn.
        self.run.said = core::mem::take(&mut self.waiting);
        self.screen = Screen::Running;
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
        let why = match code {
            ProblemCode::NotFound => words::GONE,
            ProblemCode::TooManyOpen => common::TOO_MANY,
            _ => Both("", ""),
        };
        (self.screen, self.body) = (Screen::Problem { why }, Body::Nothing);
        Change::Opened.into()
    }

    fn is_root(&self) -> bool {
        self.folder.as_str().is_empty()
    }

    fn at(&self, first: First, row: usize) -> Option<Entry<'_>> {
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
        (self.is_root() && self.from == From::List && row < OURS.len()).then_some(Entry::Ours(row))
    }

    fn rows(&self, first: First) -> usize {
        let Body::Entries(entries) = &self.body else { return 0 };
        let scripts = usize::from(first != First::Nothing) + entries.count() + usize::from(entries.is_cut());
        let ours = if self.is_root() && self.from == From::List && scripts > 0 { OURS.len() } else { 0 };
        scripts + ours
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

    fn touch_list(&mut self, selected: usize, first: First, touch: Touch, is_ok: bool) -> Step {
        let count = self.rows(first);
        if !is_ok {
            if let (Screen::List { selected, .. }, Touch::Press(_) | Touch::Repeat(_)) = (&mut self.screen, touch) {
                *selected = leap(*selected, count, touch);
            }
            return Change::Moved.into();
        }
        let selected = within(selected, count);
        self.row = selected;
        let path = match self.at(first, selected) {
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
            Some(Entry::Ours(0)) => {
                self.open_try();
                return Change::Opened.into();
            }
            Some(Entry::Ours(1)) => {
                self.open_list(From::Manage, Way::default(), 0);
                return Change::Opened.into();
            }
            Some(Entry::Ours(_)) => return Step::Go(Route::to("badusb.options")),
            Some(Entry::NotAll) | None => return Change::Stay.into(),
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

    fn touch_item(&mut self, selected: usize, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let rows = ITEM.len();
        if !is_ok {
            let (Touch::Press(_) | Touch::Repeat(_)) = touch else { return Change::Stay.into() };
            self.screen = Screen::Item { selected: step(selected, rows, touch) };
            return Change::Moved.into();
        }
        let path = self.run.path.clone();
        let name = Line::of(name_of(path.as_str()));
        let thing = Thing { path: path.clone(), name, parts: &[] };
        let errand = match ITEM[within(selected, rows)].0 {
            ItemRow::Open => return self.open(path),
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
        match view.touch(touch, is_ok, around.settings().turn, around.now) {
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
        let open = Action::press(sight.say(common::OPEN));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let icon = |sort| match sort {
                Sort::Types => Icon::Keyboard,
                Sort::Program => Icon::Program,
                Sort::Folder => Icon::Folder,
            };
            match self.at(first, at) {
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
                Some(Entry::Ours(row)) => show(Row::new(sight.say(OURS[row]), open)),
                Some(Entry::NotAll) | None => show(Row::fact(sight.say(words::NOT_ALL), "")),
            }
        };
        let empty = message(Icon::Program, sight.say(words::NONE_YET), sight.say(words::COPY_THEM));
        let count = self.rows(first);
        let list = List { count, selected: within(selected, count), row: &row, empty: Some(empty) };
        let (name, title) = self.title(sight);
        to.view(name, &Picturing::new(title, Content::List(list)));
    }

    /// The name and the title of the screen with the list.
    fn title<'a>(&'a self, sight: &Sight<'_, Options>) -> (&'static str, Label<'a>) {
        let (name, words) = if self.from == From::Manage { ("manage", words::MANAGE) } else { ("", words::SCRIPTS) };
        let folder = Name(name_of(self.folder.as_str()));
        (name, if self.is_root() { sight.say(words).into() } else { folder.into() })
    }

    fn show_item(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let path = &self.run.path;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (row, name) = ITEM[within(at, ITEM.len())];
            let action = Action::press(sight.say(if row == ItemRow::Favorite { common::CHANGE } else { common::OPEN }));
            show(match row {
                ItemRow::Favorite => {
                    let is_favorite = sight.favorites.row(&Target::Thing(path.clone())).is_some();
                    Row::new(sight.say(name), action).detail(Detail::Switch(is_favorite))
                }
                _ => Row::new(sight.say(name), action),
            });
        };
        let list = List { count: ITEM.len(), selected, row: &row, empty: None };
        to.view("item", &Picturing::new(Name(name_of(path.as_str())), Content::Menu(list)));
    }

    fn show_script(&self, window: &Window, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        if !window.is_there {
            return to.view("script", &Picturing::new(title, Content::Loading(sight.say(words::OPENING))));
        }
        if window.is_empty() {
            let message = message(Icon::Program, sight.say(words::NOTHING_IN_IT), sight.say(words::WRITE_IT));
            return to.view("script", &Picturing::new(title, Content::Message(message)));
        }
        let mut notes = Line::default();
        let uses = Use::ALL.into_iter().filter(|one| self.uses.have(*one)).take(3);
        for (one, at) in uses.zip(0..) {
            let between = if at == 0 { "" } else { "\n" };
            let words = between.chars().chain(sight.say(words::can(one)).chars());
            words.for_each(|letter| _ = notes.push(letter));
        }
        let page = Page { notes: notes.as_str(), ..window.page(Reading::Words) };
        let action = Some(Action::press(sight.say(words::RUN)).sends().commits());
        to.view("script", &Picturing { action, ..Picturing::new(title, Content::Page(page)) });
    }

    fn show_paused(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = Name(name_of(self.run.path.as_str()));
        let go_on = Action::press(sight.say(words::GO_ON)).sends().commits();
        let end = Action::press(sight.say(words::END)).commits();
        if !self.hears_back {
            let message = message(Icon::Stop, sight.say(words::PAUSED), sight.say(words::PLACE_KEPT));
            let view = Picturing::new(title, Content::Message(message));
            return to.view("paused", &Picturing { action: Some(end), right: Some(go_on), ..view });
        }
        let before = Action::press(sight.say(words::CHOOSE)).sends().commits();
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
        let close = Some(Action::press(sight.say(words::CLOSE)));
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
                    None => Content::Loading(sight.say(words::OPENING)),
                };
                to.view("line", &Picturing::new(title.as_str(), content));
            }
            (Screen::Printed, Some(window)) => {
                to.view("failed.printed", &Picturing::new(title, Content::Page(window.page(Reading::Columns))));
            }
            (Screen::Tried { .. }, Some(window)) => {
                let page = Page { notes: reason.as_str(), ..window.page(Reading::Columns) };
                let action = Some(Action::press(sight.say(words::NEXT)));
                to.view("tried", &Picturing { action, ..Picturing::new(sight.say(words::TRY), Content::Page(page)) });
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
                let more = Some(sight.say(words::DETAILS));
                to.view("failed", &Picturing { action, more, ..Picturing::new(title, Content::Message(message)) });
            }
        }
    }

    fn show_question(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let answer = |words| Action::press(sight.say(words));
        let name = name_of(self.run.path.as_str());
        let (view, title, icon, thing, yes, selected) = match &self.screen {
            Screen::Asks { what, thing, selected } => {
                let thing = if thing.as_str().is_empty() { name } else { thing.as_str() };
                let (title, icon, yes) = match what {
                    Asks::Signal => (words::SEND_THIS, Icon::Radio, common::SEND),
                    Asks::Signals => (words::SEND_UNTIL, Icon::Radio, words::ALLOW),
                    Asks::Beacon => (words::SEND_BLUETOOTH, Icon::Bluetooth, common::SEND),
                    Asks::StaysOn => (words::LEAVE_ON, Icon::Bluetooth, words::ALLOW),
                    Asks::Types => (words::LET_TYPE, Icon::Keyboard, words::ALLOW),
                    Asks::Module => (words::LET_USE, Icon::Program, words::ALLOW),
                };
                ("ask", title, icon, thing, answer(yes).sends(), *selected)
            }
            Screen::Taken { by, selected } => {
                ("taken", words::IN_USE, Icon::Usb, by.as_str(), answer(words::USE_HERE), *selected)
            }
            _ => return,
        };
        let no = if view == "ask" { words::NO } else { words::KEEP };
        let answers = [answer(no), yes];
        let question = Question { icon, thing: Name(thing), words: "", by: "", answers: &answers, selected };
        to.view(view, &Picturing::new(sight.say(title), Content::Question(question)));
    }

    /// The script waits for a yes or a no of the person.
    fn answer(&mut self, is_yes: bool, around: &mut Around<'_, '_, Options>) -> Step {
        around.lets(is_yes);
        self.screen = Screen::Running;
        Change::Opened.into()
    }

    /// Something that a script did not have to say before.
    fn hear_running(&mut self, found: Found) -> Step {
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
