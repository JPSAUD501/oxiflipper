// SPDX-License-Identifier: GPL-3.0-only

//! A screen as a program reads it. It is made from the same value as the picture, and only when somebody asks.

use core::{array, fmt::Write as _};

use oxiflipper_design::{
    Action, Axis, Content, Detail, Fact, Key, Label, Launcher, List, Message, Name, Pad, Picture, Progress, Reading,
    Row, Side, Takes, Text, View,
    system::{Lock, Passcode, Prompt, Who},
    within,
};
use oxiflipper_protocol::oxi;

use crate::shown::{Eye, Seen};

/// How many rows and how many lines one answer has.
pub(crate) const ROWS: usize = 5;
const LINES: usize = 10;
/// How long the words are that an answer has room for, in bytes.
const TEXT: usize = 64;
const SHORT: usize = 32;
/// How many bytes of a memory go in one line.
const BYTES: usize = 8;

/// One of the things that a screen says.
enum Said<'a> {
    Title(Label<'a>),
    /// How many rows there are.
    Rows(usize),
    Row(Line<'a>),
    /// It is a page, with so many lines. All that are wanted follow, also the empty ones.
    Page(Extent),
    /// How far it is from the first one.
    Line(usize, Label<'a>),
    /// A line that changes by itself, which does not make it another screen.
    News(Label<'a>),
    Ok(Action<'a>),
    /// What a held OK does, beside that.
    Held(Action<'a>),
    Back(&'a str),
}

/// One row of what is there. A program chooses it by its place, and one that OK does nothing with only says something.
struct Line<'a> {
    at: usize,
    name: Label<'a>,
    value: Label<'a>,
    /// The value changes by itself.
    is_news: bool,
    is_selected: bool,
    action: Option<Action<'a>>,
    is_coming: bool,
}

/// How long a page is. What it has may be a part of a file, with so many bytes on each side of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Extent {
    lines: usize,
    before: usize,
    after: usize,
}

type Each<'e> = &'e mut dyn FnMut(Said<'_>);

/// Which rows or lines of a long screen are wanted: so many, from this one on.
#[derive(Clone, Copy)]
struct Window {
    first: usize,
    rows: usize,
    lines: usize,
}

impl Window {
    const ALL: Self = Self { first: 0, rows: usize::MAX, lines: usize::MAX };

    /// What one answer has.
    const fn from(first: usize) -> Self {
        Self { first, rows: ROWS, lines: LINES }
    }

    fn has_row(self, at: usize) -> bool {
        at.checked_sub(self.first).is_some_and(|at| at < self.rows)
    }
}

/// Says all of a screen, with the rows and the lines that are wanted. The selected row always comes, wherever it is.
fn say(seen: Seen<'_>, window: Window, each: Each<'_>) {
    match seen {
        Seen::View(view) => say_view(view, window, each),
        Seen::Speaking { view, words, passes } => {
            for (line, at) in words.text().lines().zip(0..) {
                let line = if words.is_from_outside() { Name(line).into() } else { line.into() };
                each(if passes { Said::News(line) } else { Said::Line(at, line) });
            }
            say_view(view, window, each);
        }
        Seen::Launcher { title, launcher: Launcher { count, selected, launch, open, .. }, .. } => {
            each(Said::Title(title.into()));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                launch(at, &mut |launch| {
                    show(if launch.opens() {
                        Row::new(launch.name(), Action::press(open))
                    } else {
                        Row::fact(launch.name(), "")
                    });
                });
            };
            say_rows(&List { count: *count, selected: *selected, row: &row, empty: None }, window, each);
        }
        Seen::Prompt(Prompt { who, what, no, yes }) => {
            let (words, who, digits) = match *who {
                Who::Mod(who) | Who::Site(who) => ("", who, ""),
                Who::Unknown { words, number } => (words, number, ""),
                Who::Program { name, digits } | Who::Device { name, digits } => ("", name, digits),
                Who::Cable(words) => (words, "", ""),
            };
            say_lines([words.into(), Name(who).into(), (*what).into(), digits.into()], each);
            each(Said::Ok(yes.commits()));
            each(Said::Back(no));
        }
        Seen::Lock(Lock { time, half, date, note, hint, .. }) => {
            each(Said::News((*time).into()));
            each(Said::Line(3, (*half).into()));
            each(Said::Line(4, (*date).into()));
            each(Said::Line(1, (*note).into()));
            each(Said::Back(hint));
        }
        // How much of it was given is for nobody else.
        Seen::Passcode(Passcode { heading, hint, .. }) => say_lines([(*heading).into(), (*hint).into()], each),
    }
}

fn say_lines<const COUNT: usize>(lines: [Label<'_>; COUNT], each: Each<'_>) {
    for (line, at) in lines.into_iter().zip(0..) {
        each(Said::Line(at, line));
    }
}

fn say_view(view: &View<'_>, window: Window, each: Each<'_>) {
    each(Said::Title(view.title));
    match &view.content {
        Content::List(list) | Content::Menu(list) => match list {
            List { count: 0, empty: Some(message), .. } => say_message(message, each),
            _ => {
                say_rows(list, window, each);
                return view.back.into_iter().for_each(|back| each(Said::Back(back)));
            }
        },
        Content::Message(message) | Content::Invite(message) => say_message(message, each),
        Content::Journey(journey) => {
            say_lines([journey.heading.into(), journey.body.into()], each);
            say_percent(journey.percent, each);
        }
        Content::Loading(words) => say_lines([(*words).into()], each),
        Content::Question(question) => {
            let answer = |at: usize| question.answers.get(at).map(|yes| if at == 0 { *yes } else { yes.commits() });
            let about = [question.thing.into(), question.words.into(), Name(question.by).into()];
            say_choice(&about, question.answers.len(), question.selected, &answer, window, each);
        }
        Content::Found(found) => {
            let action = |at: usize| found.actions.get(at).copied();
            let about = [found.thing.into(), view.note.unwrap_or("".into())];
            say_choice(&about, found.actions.len(), found.selected, &action, window, each);
        }
        Content::Pad(pad) => {
            say_pad(pad, window, each);
            return view.held.into_iter().for_each(|action| each(Said::Held(action)));
        }
        Content::Value(value) => {
            each(Said::Rows(1 + value.facts.len()));
            let number = Fact::new(value.number, value.state);
            say_facts([number].iter().chain(value.facts), window, &|value| value.into(), each);
        }
        Content::Dial(dialing) => {
            let dial = dialing.dial;
            let words = if dial.word().is_empty() { dialing.unit } else { dial.word() };
            say_lines([Name(dial.text()).into(), words.into(), dialing.note.into()], each);
        }
        Content::Details(details) => {
            each(Said::Rows(details.facts.len()));
            say_facts(details.facts.iter(), window, &|value| Name(value).into(), each);
        }
        Content::Page(page) => match page.reading {
            Reading::Words(text) | Reading::Columns(text) => {
                let all = pieces(page.notes).count() + pieces(text).count();
                each(Said::Page(Extent { lines: all, before: page.before, after: page.after }));
                let lines = pieces(page.notes).map(Label::from).chain(pieces(text).map(|piece| Name(piece).into()));
                for (line, at) in lines.zip(0..).skip(window.first).take(window.lines) {
                    each(Said::Line(at, line));
                }
            }
            Reading::Bytes(bytes) => {
                let all = bytes.count.div_ceil(BYTES);
                each(Said::Page(Extent { lines: all, ..Extent::default() }));
                // A file may have millions of them, and what tells one screen from another needs no more than a part.
                for at in (window.first..all).take(window.lines.min(LINES)) {
                    let mut line = Text::<SHORT>::from_format(format_args!("{:04X} ", at * BYTES));
                    for at in (at * BYTES..bytes.count).take(BYTES) {
                        // A text that has room takes all that it is given.
                        let _ = match (bytes.byte)(at) {
                            Some(byte) => write!(line, " {byte:02X}"),
                            None => write!(line, " ??"),
                        };
                    }
                    each(Said::Line(at, line.as_str().into()));
                }
            }
        },
        Content::Graph(graph) => {
            each(Said::News(graph.number.into()));
            each(Said::Line(1, graph.unit.into()));
            view.note.into_iter().for_each(|note| each(Said::Line(2, note)));
        }
        Content::Keyboard { keyboard, words } => {
            let text = if keyboard.is_secret() { "" } else { keyboard.text() };
            say_lines([Name(text).into(), words.taken.into()], each);
            keyboard.action(words).into_iter().for_each(|action| each(Said::Ok(action)));
        }
        Content::Typewriter { typewriter, words } => {
            let told = typewriter.told(words);
            typewriter.action(&told).into_iter().for_each(|action| each(Said::Ok(action)));
        }
        Content::Drawing(_) => {}
    }
    view.action.into_iter().for_each(|action| each(Said::Ok(action)));
    view.held.into_iter().for_each(|action| each(Said::Held(action)));
    view.back.into_iter().for_each(|back| each(Said::Back(back)));
}

fn say_message(message: &Message<'_>, each: Each<'_>) {
    say_lines([message.heading.into(), message.body.into()], each);
    match message.picture {
        Picture::Number(number) | Picture::Rings(number) => each(Said::Line(2, number.into())),
        Picture::Pins(pins) => {
            for ((pin, word), at) in pins.iter().zip(2..) {
                each(Said::Line(at, Text::<SHORT>::from_format(format_args!("{pin} {word}")).as_str().into()));
            }
        }
        _ => {}
    }
    if let Some(Progress::Known(percent) | Progress::Paused(percent) | Progress::Left(percent)) = message.progress {
        say_percent(percent, each);
    }
}

fn say_percent(percent: u8, each: Each<'_>) {
    each(Said::News(Text::<SHORT>::from_format(format_args!("{percent}%")).as_str().into()));
}

/// The rows of this answer, and the selected one.
fn asked_for(count: usize, selected: usize, window: Window) -> impl Iterator<Item = usize> {
    let apart = Some(selected).filter(|at| *at < count && !window.has_row(*at));
    (window.first..count.min(window.first.saturating_add(window.rows))).chain(apart)
}

fn say_rows(list: &List<'_>, window: Window, each: Each<'_>) {
    let List { count, selected, row, .. } = *list;
    each(Said::Rows(count));
    // A list that shrinks can leave the selection past its end.
    let selected = if count == 0 { 0 } else { within(selected, count) };
    for at in asked_for(count, selected, window) {
        row(at, &mut |row| {
            let mut amount = Text::<SHORT>::default();
            let (value, is_news) = match row.detail {
                Detail::Text(text) | Detail::Choice(text) => (text, false),
                Detail::News(text) => (text, true),
                Detail::Switch(is_on) => (if is_on { "on" } else { "off" }.into(), false),
                Detail::Chosen(true) => ("chosen".into(), false),
                Detail::Carried => (CARRIED.into(), false),
                Detail::Strength(bars) => {
                    let _ = write!(amount, "{bars}/4");
                    (amount.as_str().into(), true)
                }
                Detail::Level(percent) => {
                    let _ = write!(amount, "{percent}%");
                    (amount.as_str().into(), false)
                }
                Detail::None | Detail::Chosen(false) | Detail::More => ("".into(), false),
            };
            let is_selected = at == selected;
            let Row { name, action, is_coming, .. } = row;
            each(Said::Row(Line { at, name, value, is_news, is_selected, action, is_coming }));
            // Another row has to be selected first.
            row.held.filter(|_| is_selected).into_iter().for_each(|held| each(Said::Held(held)));
        });
    }
}

/// The value of a row that Up and Down take somewhere else, instead of going to the next one.
const CARRIED: &str = "carried";

/// What it is about comes after the answers, as a row that says something, so that the first answer is the first row.
fn say_choice<'a>(
    about: &[Label<'_>],
    count: usize,
    selected: usize,
    action: &dyn Fn(usize) -> Option<Action<'a>>,
    window: Window,
    each: Each<'_>,
) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let words = about.iter().filter(|words| !words.text().is_empty());
        let words = at.checked_sub(count).and_then(|at| words.copied().nth(at)).unwrap_or("".into());
        show(action(at).map_or(Row::fact(words, ""), Row::of));
    };
    let words = about.iter().filter(|words| !words.text().is_empty()).count();
    say_rows(&List { count: count + words, selected, row: &row, empty: None }, window, each);
}

fn say_facts<'a>(
    facts: impl Iterator<Item = &'a Fact<'a>>,
    window: Window,
    value: &dyn Fn(&'a str) -> Label<'a>,
    each: Each<'_>,
) {
    for (fact, at) in facts.zip(0..).skip(window.first).take(window.rows) {
        let (name, value) = (fact.name.into(), value(fact.value));
        let (is_news, is_selected, is_coming) = (false, false, false);
        each(Said::Row(Line { at, name, value, is_news, is_selected, action: None, is_coming }));
    }
}

/// The row of each key is at the place of the key, and choosing it presses the key.
fn say_pad(pad: &Pad<'_>, window: Window, each: Each<'_>) {
    each(Said::Rows(Key::Back as usize));
    let mut key = |key: Key, name: &str, does: Option<Action<'_>>| {
        if window.has_row(key as usize) {
            let value = ["Up", "Down", "Left", "Right", "OK", "Back"][key as usize].into();
            let (at, name, action) = (key as usize, name.into(), does);
            let (is_news, is_selected, is_coming) = (false, false, false);
            each(Said::Row(Line { at, name, value, is_news, is_selected, action, is_coming }));
        }
    };
    for (axis, keys) in [(pad.vertical, [Key::Up, Key::Down]), (pad.horizontal, [Key::Left, Key::Right])] {
        match axis {
            Axis::Adjust(name) => {
                // Up is more, and so is Right.
                let signs = if keys[0] == Key::Up { ["+", "−"] } else { ["−", "+"] };
                for (at, sign) in keys.into_iter().zip(signs) {
                    let words = Text::<TEXT>::from_format(format_args!("{name} {sign}"));
                    key(at, words.as_str(), Some(Action::press(words.as_str()).sends()));
                }
            }
            Axis::Pair(one, other) => {
                for (at, side) in keys.into_iter().zip([one, other]) {
                    let words = side.map_or("", Side::words);
                    let press = Action::press(words);
                    key(at, words, side.map(|side| if side.is_command() { press.sends() } else { press }));
                }
            }
        }
    }
    key(Key::Ok, pad.center.label, Some(pad.center));
}

/// A long text in pieces that an answer has room for, each up to the end of a line or of a word if there is one.
fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let mut left = text;
    core::iter::from_fn(move || {
        let most = &left[..left.floor_char_boundary(TEXT)];
        let end = match most.find('\n') {
            Some(end) => end + 1,
            None if most.len() == left.len() => most.len(),
            None => most.rfind(' ').map_or(most.len(), |space| space + 1),
        };
        let (piece, rest) = left.split_at(end);
        left = rest;
        (!piece.is_empty()).then(|| piece.trim_end_matches('\n'))
    })
}

const fn kind(seen: Seen<'_>) -> oxi::ScreenKind {
    use oxi::ScreenKind as Kind;
    match seen {
        Seen::View(view) | Seen::Speaking { view, .. } => match view.content {
            Content::List(_) => Kind::List,
            // It decides nothing, as a menu of the thing that was found.
            Content::Menu(_) | Content::Found(_) => Kind::Menu,
            Content::Message(_) | Content::Invite(_) | Content::Journey(_) | Content::Loading(_) => Kind::Message,
            Content::Question(_) => Kind::Question,
            Content::Pad(_) => Kind::Pad,
            Content::Value(_) | Content::Dial(_) => Kind::Value,
            Content::Details(_) => Kind::Details,
            Content::Page(_) => Kind::Page,
            Content::Graph(_) => Kind::Graph,
            Content::Keyboard { .. } | Content::Typewriter { .. } => Kind::Keyboard,
            Content::Drawing(_) => Kind::Drawing,
        },
        Seen::Launcher { .. } => Kind::List,
        Seen::Prompt(_) => Kind::Question,
        Seen::Lock(_) | Seen::Passcode(_) => Kind::Message,
    }
}

/// All of a text, or its two ends when it is too long, because names that begin the same often end in another way.
fn cut<const BYTES: usize>(text: &str) -> Text<BYTES> {
    const LEFT_OUT: &str = "…";
    Text::whole(text).unwrap_or_else(|| {
        let end = (BYTES - LEFT_OUT.len()) / 2;
        let start = BYTES - LEFT_OUT.len() - end;
        let (start, end) = (text.floor_char_boundary(start), text.ceil_char_boundary(text.len() - end));
        Text::from_format(format_args!("{}{LEFT_OUT}{}", &text[..start], &text[end..]))
    })
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Words<const BYTES: usize> {
    text: Text<BYTES>,
    is_from_outside: bool,
}

impl<const BYTES: usize> Words<BYTES> {
    fn of(label: Label<'_>) -> Self {
        Self { text: cut(label.text()), is_from_outside: label.is_from_outside() }
    }

    fn lend(&self) -> oxi::Text<'_> {
        oxi::Text { text: self.text.as_str(), is_from_outside: self.is_from_outside }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Does {
    label: Text<SHORT>,
    is_held: bool,
    sends: bool,
}

impl Does {
    fn of(action: Action<'_>) -> Self {
        let is_held = action.takes == Takes::Hold;
        Self { label: cut(action.label), is_held, sends: action.sends }
    }

    fn lend(&self) -> oxi::ScreenAction<'_> {
        oxi::ScreenAction { label: self.label.as_str(), is_held: self.is_held, sends: self.sends }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct KeptRow {
    /// 0 for a row that OK does nothing with.
    node: u32,
    name: Words<TEXT>,
    value: Words<SHORT>,
    is_selected: bool,
    is_coming: bool,
    ok: Option<Does>,
}

impl KeptRow {
    fn lend(&self) -> oxi::ScreenRow<'_> {
        // The value has no mark of its own, so the name has it for both.
        let is_from_outside = self.name.is_from_outside || self.value.is_from_outside;
        oxi::ScreenRow {
            node: self.node,
            text: Some(oxi::Text { text: self.name.text.as_str(), is_from_outside }),
            value: self.value.text.as_str(),
            is_selected: self.is_selected,
            is_coming: self.is_coming,
            ok: self.ok.as_ref().map(Does::lend),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Kept {
    Rows {
        count: usize,
        first: usize,
        rows: [Option<KeptRow>; ROWS],
    },
    Lines {
        extent: Extent,
        first: usize,
        /// The lines are those of a page, which has empty ones too. Any other screen says only what there is.
        is_page: bool,
        lines: [Option<Words<TEXT>>; LINES],
    },
}

impl Kept {
    const fn lines(extent: Extent, first: usize, is_page: bool) -> Self {
        Self::Lines { extent, first, is_page, lines: [const { None }; LINES] }
    }
}

/// A screen as data, for `screen.look`. It keeps what it says, because the screen may be another one by the time that
/// all of it was sent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    revision: u32,
    name: Text<SHORT>,
    kind: oxi::ScreenKind,
    says: oxi::ScreenSays,
    is_locked: bool,
    title: Words<TEXT>,
    content: Kept,
    ok: Option<Does>,
    held: Option<Does>,
    back: Text<SHORT>,
}

impl Look {
    pub(crate) fn new(revision: u32, says: oxi::ScreenSays, is_locked: bool) -> Self {
        Self {
            revision,
            name: Text::default(),
            kind: oxi::ScreenKind::Drawing,
            says,
            is_locked,
            title: Words::default(),
            content: Kept::lines(Extent::default(), 0, false),
            ok: None,
            held: None,
            back: Text::default(),
        }
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// Such as "infrared.learned".
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// The message for it. What it has room for is what the message has room for.
    pub fn lend<R>(&self, with: impl FnOnce(&oxi::Screen<'_>) -> R) -> R {
        let (rows, lines);
        let content = match &self.content {
            Kept::Rows { count, first, rows: kept } => {
                let filled = kept.iter().flatten().count();
                rows = array::from_fn::<_, ROWS, _>(|at| kept[at].as_ref().map(KeptRow::lend).unwrap_or_default());
                oxi::ScreenContent::Rows(oxi::ScreenRows {
                    count: *count as u32,
                    first: *first as u32,
                    rows: &rows[..filled],
                })
            }
            Kept::Lines { extent, first, lines: kept, .. } => {
                let filled = kept.iter().flatten().count();
                lines = array::from_fn::<_, LINES, _>(|at| kept[at].as_ref().map(Words::lend).unwrap_or_default());
                oxi::ScreenContent::Lines(oxi::ScreenLines {
                    lines: &lines[..filled],
                    count: extent.lines as u32,
                    first: *first as u32,
                    bytes_before: extent.before as u32,
                    bytes_after: extent.after as u32,
                })
            }
        };
        with(&oxi::Screen {
            revision: self.revision,
            name: self.name(),
            kind: self.kind,
            says: self.says,
            is_locked: self.is_locked,
            title: (!self.title.text.as_str().is_empty()).then(|| self.title.lend()),
            ok: self.ok.as_ref().map(Does::lend),
            held: self.held.as_ref().map(Does::lend),
            back: self.back.as_str(),
            content,
        })
    }

    fn take(&mut self, said: Said<'_>, from: usize) {
        match said {
            Said::Title(title) => self.title = Words::of(title),
            Said::Rows(count) => {
                self.content = Kept::Rows { count, first: from.min(count), rows: [const { None }; ROWS] };
            }
            Said::Row(line) => {
                if let Kept::Rows { rows, .. } = &mut self.content
                    && line.at >= from
                    && line.at < from + ROWS
                    && let Some(free) = rows.iter_mut().find(|row| row.is_none())
                {
                    *free = Some(KeptRow {
                        node: if line.action.is_some() || line.is_coming { node(line.at) } else { 0 },
                        name: Words::of(line.name),
                        value: Words::of(line.value),
                        is_selected: line.is_selected,
                        is_coming: line.is_coming,
                        ok: line.action.map(Does::of),
                    });
                }
            }
            Said::Page(extent) => self.content = Kept::lines(extent, from.min(extent.lines), true),
            Said::Line(_, line) | Said::News(line) => {
                let Kept::Lines { extent, first, is_page, lines } = &mut self.content else { return };
                if !*is_page {
                    if line.text().is_empty() {
                        return;
                    }
                    extent.lines += 1;
                    *first = from.min(extent.lines);
                    if extent.lines <= from {
                        return;
                    }
                }
                if let Some(free) = lines.iter_mut().find(|line| line.is_none()) {
                    *free = Some(Words::of(line));
                }
            }
            Said::Ok(action) => self.ok = Some(Does::of(action)),
            Said::Held(action) => self.held = Some(Does::of(action)),
            Said::Back(back) => self.back = cut(back),
        }
    }
}

/// How a program names a row. 0 is for those that it cannot choose.
const fn node(at: usize) -> u32 {
    at as u32 + 1
}

/// Fills a [`Look`], from this row or line on.
pub(crate) struct Reader<'a> {
    pub look: &'a mut Look,
    pub first: usize,
}

impl Eye for Reader<'_> {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>) {
        let dot = if area.is_empty() || name.is_empty() { "" } else { "." };
        self.look.name = Text::from_format(format_args!("{area}{dot}{name}"));
        self.look.kind = kind(seen);
        say(seen, Window::from(self.first), &mut |said| self.look.take(said, self.first));
    }
}

/// All that a screen says, in short, without what changes by itself. While it is the same, the screen is too. A program
/// reads a long one in parts, so all of it counts, wherever the program is.
pub(crate) struct Digest {
    sum: u32,
}

impl Digest {
    pub const fn new() -> Self {
        Self { sum: 0x811c_9dc5 }
    }

    pub const fn sum(&self) -> u32 {
        self.sum
    }

    /// FNV-1a. What comes between two texts is in none of them.
    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes.iter().chain(&[0xff]) {
            self.sum = (self.sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
        }
    }

    fn add_action(&mut self, action: Option<Action<'_>>) {
        let Some(Action { label, takes, sends, commits }) = action else { return self.add(&[]) };
        self.add(label.as_bytes());
        self.add(&[takes as u8, u8::from(sends), u8::from(commits)]);
    }
}

impl Eye for Digest {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>) {
        [area, name].into_iter().for_each(|text| self.add(text.as_bytes()));
        self.add(&[kind(seen) as u8]);
        say(seen, Window::ALL, &mut |said| match said {
            Said::Title(title) => self.add(title.text().as_bytes()),
            Said::Rows(count) | Said::Page(Extent { lines: count, .. }) => self.add(&count.to_le_bytes()),
            Said::Row(line) => {
                self.add(&line.at.to_le_bytes());
                self.add(line.name.text().as_bytes());
                self.add(if line.is_news { &[] } else { line.value.text().as_bytes() });
                self.add(&[u8::from(line.is_selected)]);
                self.add_action(line.action);
            }
            Said::Line(at, line) => {
                self.add(&at.to_le_bytes());
                self.add(line.text().as_bytes());
            }
            Said::News(..) => {}
            Said::Ok(action) | Said::Held(action) => self.add_action(Some(action)),
            Said::Back(back) => self.add(back.as_bytes()),
        });
    }
}

/// How a program gets to what it chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    /// This key does it.
    Press(Key),
    /// It is selected, and OK does it.
    Ok,
    /// It is selected, and is not read yet.
    Coming,
    /// This key takes the selection closer. So many are left.
    Step { key: Key, left: usize },
}

/// Finds the way to a row of the screen that is there.
pub(crate) struct Finder {
    pub node: u32,
    pub way: Option<Way>,
}

impl Eye for Finder {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        let Some(wanted) = self.node.checked_sub(1).map(|at| at as usize) else { return };
        let is_pad = matches!(seen, Seen::View(View { content: Content::Pad(_), .. }));
        let (mut selected, mut is_there, mut is_coming, mut is_carried) = (None, false, false, false);
        say(seen, Window { rows: 1, ..Window::from(wanted) }, &mut |said| {
            if let Said::Row(line) = said {
                is_coming |= line.at == wanted && line.is_coming;
                is_there |= line.at == wanted && (line.action.is_some() || line.is_coming);
                if line.is_selected {
                    selected = Some(line.at);
                    is_carried = line.value.text() == CARRIED && !line.value.is_from_outside();
                }
            }
        });
        self.way = match selected {
            _ if !is_there => None,
            None if is_pad => Key::ALL.get(wanted).copied().map(Way::Press),
            None => None,
            Some(selected) if selected == wanted => Some(if is_coming { Way::Coming } else { Way::Ok }),
            Some(_) if is_carried => None,
            Some(_) if let Seen::Launcher { launcher, turn, .. } = seen => {
                launcher.way(wanted, turn).map(|(key, left)| Way::Step { key, left })
            }
            Some(selected) => {
                let key = if selected < wanted { Key::Down } else { Key::Up };
                Some(Way::Step { key, left: selected.abs_diff(wanted) })
            }
        };
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    #[test]
    fn what_has_no_room_says_so_and_keeps_both_ends() {
        let cut = |text: &str| std::string::String::from(cut::<16>(text).as_str());
        assert_eq!(cut("Portão da garagem 2"), "Portão…agem 2");
        assert_eq!(cut("sixteen letters!"), "sixteen letters!");
        assert!(cut(&"🐬".repeat(9)).len() <= 16);
    }

    #[test]
    fn a_long_text_is_read_whole_in_pieces() {
        let text =
            "First line\n\nA line that is much longer than what one piece of an answer has room for, ção após ção";
        assert!(pieces(text).all(|piece| piece.len() <= TEXT));
        let whole = pieces(text).flat_map(str::chars).filter(|letter| *letter != '\n');
        assert!(whole.eq(text.chars().filter(|letter| *letter != '\n')));
        let endless = "é".repeat(200);
        assert!(pieces(&endless).flat_map(str::chars).eq(endless.chars()));
    }
}
