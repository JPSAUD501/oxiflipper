// SPDX-License-Identifier: GPL-3.0-only

//! A screen as a program reads it. It is made from the same value as the picture, and only when somebody asks.

use core::fmt::{self, Write as _};

use oxiflipper_design::{
    Action, Axis, Content, Detail, Fact, Key, Label, Launcher, List, Message, Name, Pad, Picture, Progress, Reading,
    Row, Takes, Text, View,
    system::{Lock, Passcode, Prompt, Who},
    within,
};
use oxiflipper_protocol::{Kept, Write, Writer, oxi};

use crate::shown::{Eye, Seen};

mod read;

/// How many rows and how many lines one answer has.
pub(crate) const ROWS: usize = 5;
const LINES: usize = 10;
/// How long the words are that an answer has room for, in bytes.
const TEXT: usize = 64;
const SHORT: usize = 32;
/// How many bytes of a memory go in one line.
const BYTES: usize = 8;

/// One row of what is there. A program chooses it by its place, and one that OK does nothing with only says something.
struct Line<'a> {
    at: usize,
    is_selected: bool,
    row: &'a Row<'a>,
    /// What its detail says, in words.
    value: Label<'a>,
    /// The value changes by itself.
    is_news: bool,
}

impl Line<'_> {
    const fn is_there(&self) -> bool {
        self.row.action.is_some() || self.row.is_coming
    }
}

/// How long a page is. What it has may be a part of a file, with so many bytes on each side of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Extent {
    lines: usize,
    before: usize,
    after: usize,
}

/// Whoever is told what a screen says, one thing after the other. What it does nothing with it leaves out.
trait Hears {
    fn title(&mut self, _: Label<'_>) {}

    /// How many rows there are. Those that are wanted follow.
    fn rows(&mut self, _: usize) {}

    fn row(&mut self, _: &Line<'_>) {}

    /// Something in this place of the screen. It is empty where there is nothing.
    fn words(&mut self, _: usize, _: Label<'_>) {}

    /// Words that change by themselves, which does not make it another screen.
    fn news(&mut self, _: Label<'_>) {}

    /// A line of a page, so far from the first one. An empty one is a line, too.
    fn line(&mut self, _: usize, _: Label<'_>) {}

    /// The page is over, and this is how long all of it is.
    fn page(&mut self, _: Extent) {}

    /// What OK does, or what a held OK does beside that.
    fn does(&mut self, _is_held: bool, _: Action<'_>) {}

    fn back(&mut self, _: &str) {}
}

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

    const fn has_row(self, at: usize) -> bool {
        at.wrapping_sub(self.first) < self.rows
    }

    const fn has_line(self, at: usize) -> bool {
        at.wrapping_sub(self.first) < self.lines
    }

    /// The wanted row that comes after so many others. The selected one always comes, wherever it is.
    fn row(self, after: usize, count: usize, selected: usize) -> Option<usize> {
        let here = self.rows.min(count.saturating_sub(self.first));
        if after < here {
            return Some(self.first + after);
        }
        (after == here && selected < count && !self.has_row(selected)).then_some(selected)
    }
}

/// Says all of a screen, with the rows and the lines that are wanted.
fn say(seen: Seen<'_>, window: Window, to: &mut dyn Hears) {
    match seen {
        Seen::View(view) => say_view(view, window, to),
        Seen::Speaking { view, words, passes } => {
            for (line, at) in words.text().lines().zip(0..) {
                let line = if words.is_from_outside() { Name(line).into() } else { line.into() };
                if passes { to.news(line) } else { to.words(at, line) }
            }
            say_view(view, window, to);
        }
        Seen::Launcher { title, launcher: Launcher { count, selected, launch, open, .. }, .. } => {
            to.title(title.into());
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                launch(at, &mut |launch| {
                    let mut row = Row::fact(launch.name(), "");
                    row.action = launch.opens().then(|| Action::press(open));
                    show(row);
                });
            };
            say_rows(&List { count: *count, selected: *selected, row: &row, empty: None }, window, to);
        }
        Seen::Prompt(Prompt { who, what, no, yes }) => {
            let (words, who, digits) = match *who {
                Who::Mod(who) | Who::Site(who) => ("", who, ""),
                Who::Unknown { words, number } => (words, number, ""),
                Who::Program { name, digits } | Who::Device { name, digits } => ("", name, digits),
                Who::Cable(words) => (words, "", ""),
            };
            say_words(&[words.into(), Name(who).into(), (*what).into(), digits.into()], to);
            to.does(false, yes.commits());
            to.back(no);
        }
        Seen::Lock(Lock { time, half, date, note, hint, .. }) => {
            to.news((*time).into());
            say_words(&[(*half).into(), (*date).into(), (*note).into()], to);
            to.back(hint);
        }
        // How much of it was given is for nobody else.
        Seen::Passcode(Passcode { heading, hint, .. }) => say_words(&[(*heading).into(), (*hint).into()], to),
    }
}

fn say_words(words: &[Label<'_>], to: &mut dyn Hears) {
    for (at, words) in words.iter().enumerate() {
        to.words(at, *words);
    }
}

fn say_view(view: &View<'_>, window: Window, to: &mut dyn Hears) {
    to.title(view.title);
    let note = view.note.unwrap_or("".into());
    let (mut ok, mut held, mut back) = (view.action, view.held, view.back);
    match &view.content {
        Content::List(List { count: 0, empty: Some(message), .. })
        | Content::Menu(List { count: 0, empty: Some(message), .. })
        | Content::Message(message)
        | Content::Invite(message) => say_message(message, to),
        Content::List(list) | Content::Menu(list) => {
            say_rows(list, window, to);
            // Each of them says its own.
            (ok, held) = (None, None);
        }
        Content::Journey(journey) => {
            say_words(&[journey.heading.into(), journey.body.into()], to);
            say_percent(journey.percent, to);
        }
        Content::Loading(words) => say_words(&[(*words).into()], to),
        Content::Question(question) => {
            let about = [question.thing.into(), question.words.into(), Name(question.by).into()];
            say_choice(question.answers, true, question.selected, &about, window, to);
        }
        Content::Found(found) => {
            say_choice(found.actions, false, found.selected, &[found.thing.into(), note], window, to);
        }
        Content::Pad(pad) => {
            say_pad(pad, window, to);
            (ok, back) = (None, None);
        }
        Content::Value(value) => say_facts(&[Fact::new(value.number, value.state)], value.facts, window, to),
        Content::Dial(dialing) => {
            let dial = dialing.dial;
            let words = if dial.word().is_empty() { dialing.unit } else { dial.word() };
            say_words(&[Name(dial.text()).into(), words.into(), dialing.note.into()], to);
        }
        Content::Details(details) => say_facts(&[], details.facts, window, to),
        Content::Page(page) => match page.reading {
            Reading::Words(text) | Reading::Columns(text) => {
                let mut lines = 0;
                for (mut left, is_ours) in [(page.notes, true), (text, false)] {
                    while !left.is_empty() {
                        let (piece, rest) = piece(left);
                        if window.has_line(lines) {
                            to.line(lines, if is_ours { piece.into() } else { Name(piece).into() });
                        }
                        (left, lines) = (rest, lines + 1);
                    }
                }
                to.page(Extent { lines, before: page.before, after: page.after });
            }
            Reading::Bytes(bytes) => {
                let lines = bytes.count.div_ceil(BYTES);
                // A file may have millions of them, and what tells one screen from another needs no more than a part.
                for at in (window.first..lines).take(window.lines.min(LINES)) {
                    let mut line = Text::<TEXT>::default();
                    push_hex(&mut line, at * BYTES, 4);
                    line.push(' ');
                    for at in (at * BYTES..bytes.count).take(BYTES) {
                        line.push(' ');
                        match (bytes.byte)(at) {
                            Some(byte) => push_hex(&mut line, byte.into(), 2),
                            None => _ = line.push_all("??"),
                        }
                    }
                    to.line(at, line.as_str().into());
                }
                to.page(Extent { lines, ..Extent::default() });
            }
        },
        Content::Graph(graph) => {
            to.news(graph.number.into());
            say_words(&[graph.unit.into(), note], to);
        }
        Content::Keyboard { keyboard, words } => {
            let text = if keyboard.is_secret() { "" } else { keyboard.text() };
            say_words(&[Name(text).into(), words.taken.into()], to);
            keyboard.action(words).into_iter().for_each(|action| to.does(false, action));
        }
        Content::Typewriter(typing) => typing.act(&mut |action| to.does(false, action)),
        Content::Drawing(_) => {}
    }
    if let Some(action) = ok {
        to.does(false, action);
    }
    if let Some(action) = held {
        to.does(true, action);
    }
    if let Some(back) = back {
        to.back(back);
    }
}

fn say_message(message: &Message<'_>, to: &mut dyn Hears) {
    say_words(&[message.heading.into(), message.body.into()], to);
    match message.picture {
        Picture::Number(number) | Picture::Rings(number) => to.words(2, number.into()),
        Picture::Pins(pins) => {
            for ((pin, word), at) in pins.iter().zip(2..) {
                let mut line = amount(*pin, " ");
                // What has no room is left out.
                let _ = line.write_str(word);
                to.words(at, line.as_str().into());
            }
        }
        _ => {}
    }
    if let Some(Progress::Known(percent) | Progress::Paused(percent) | Progress::Left(percent)) = message.progress {
        say_percent(percent, to);
    }
}

fn say_percent(percent: u8, to: &mut dyn Hears) {
    to.news(amount(percent, "%").as_str().into());
}

/// A number, and what comes right after it.
fn amount(number: u8, unit: &str) -> Text<TEXT> {
    let mut text = Text::default();
    text.push_number(number.into());
    text.push_all(unit);
    text
}

fn push_hex(to: &mut Text<TEXT>, number: usize, digits: u32) {
    let digits = digits.max((usize::BITS - number.leading_zeros()).div_ceil(4));
    for digit in (0..digits).rev() {
        to.push(char::from(b"0123456789ABCDEF"[number >> (4 * digit) & 0xf]));
    }
}

fn say_rows(list: &List<'_>, window: Window, to: &mut dyn Hears) {
    // A list that shrinks can leave the selection past its end.
    let (count, selected) = (list.count, within(list.selected, list.count));
    to.rows(count);
    let mut said = 0;
    while let Some(at) = window.row(said, count, selected) {
        (list.row)(at, &mut |row| say_row(at, at == selected, &row, to));
        said += 1;
    }
}

/// The value of a row that Up and Down take somewhere else, instead of going to the next one.
const CARRIED: &str = "carried";

fn say_row(at: usize, is_selected: bool, row: &Row<'_>, to: &mut dyn Hears) {
    let counted;
    let value = match row.detail {
        Detail::Text(text) | Detail::Choice(text) | Detail::News(text) => text,
        Detail::Strength(number) | Detail::Level(number) => {
            counted = amount(number, if matches!(row.detail, Detail::Level(_)) { "%" } else { "/4" });
            counted.as_str().into()
        }
        Detail::Switch(true) => "on".into(),
        Detail::Switch(false) => "off".into(),
        Detail::Chosen(true) => "chosen".into(),
        Detail::Carried => CARRIED.into(),
        Detail::None | Detail::Chosen(false) | Detail::More => "".into(),
    };
    let is_news = matches!(row.detail, Detail::News(_) | Detail::Strength(_));
    to.row(&Line { at, is_selected, row, value, is_news });
    // Another row has to be selected first.
    if let Some(held) = row.held.filter(|_| is_selected) {
        to.does(true, held);
    }
}

/// What it is about comes after the answers, as rows that say something, so that the first answer is the first row. All
/// answers of a question but the first one decide something.
fn say_choice(
    answers: &[Action<'_>],
    is_question: bool,
    selected: usize,
    about: &[Label<'_>],
    window: Window,
    to: &mut dyn Hears,
) {
    let said = |words: &&Label<'_>| !words.text().is_empty();
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        show(match answers.get(at) {
            Some(answer) if is_question && at > 0 => Row::of(answer.commits()),
            Some(answer) => Row::of(*answer),
            None => Row::fact(about.iter().filter(said).nth(at - answers.len()).copied().unwrap_or("".into()), ""),
        });
    };
    let count = answers.len() + about.iter().filter(said).count();
    say_rows(&List { count, selected, row: &row, empty: None }, window, to);
}

/// What a value says comes first, in our words. All others are from a thing, and nobody knows whose words they are.
fn say_facts(ours: &[Fact<'_>], facts: &[Fact<'_>], window: Window, to: &mut dyn Hears) {
    to.rows(ours.len() + facts.len());
    for (at, fact) in ours.iter().chain(facts).enumerate() {
        if window.has_row(at) {
            let value = if ours.is_empty() { Name(fact.value).into() } else { Label::from(fact.value) };
            say_row(at, false, &Row::fact(fact.name, value), to);
        }
    }
}

/// The row of each key is at the place of the key, and choosing it presses the key.
fn say_pad(pad: &Pad<'_>, window: Window, to: &mut dyn Hears) {
    const KEYS: [&str; Key::Back as usize] = ["Up", "Down", "Left", "Right", "OK"];
    to.rows(KEYS.len());
    for (at, key) in KEYS.into_iter().enumerate() {
        if !window.has_row(at) {
            continue;
        }
        let is_upright = at < Key::Left as usize;
        let is_second = at % 2 == 1;
        let mut words = Text::<TEXT>::default();
        let action = match if is_upright { pad.vertical } else { pad.horizontal } {
            _ if at == Key::Ok as usize => Some(pad.center),
            Axis::Adjust(name) => {
                // Up is more, and so is Right.
                let _ = words
                    .write_str(name)
                    .and_then(|()| words.write_str(if is_upright == is_second { " −" } else { " +" }));
                Some(Action::press(words.as_str()).sends())
            }
            Axis::Pair(one, other) => if is_second { other } else { one }.map(|side| {
                let press = Action::press(side.words());
                if side.is_command() { press.sends() } else { press }
            }),
        };
        let mut row = Row::fact(action.map_or("", |action| action.label), key);
        row.action = action;
        say_row(at, false, &row, to);
    }
}

/// The first piece of a long text that an answer has room for, and what comes after it. It goes up to the end of a line,
/// or of a word if there is one.
fn piece(text: &str) -> (&str, &str) {
    let most = &text.as_bytes()[..text.floor_char_boundary(TEXT)];
    let end = match most.iter().position(|byte| *byte == b'\n') {
        Some(end) => end + 1,
        None if most.len() == text.len() => most.len(),
        None => most.iter().rposition(|byte| *byte == b' ').map_or(most.len(), |space| space + 1),
    };
    let (piece, rest) = text.split_at_checked(end).unwrap_or((text, ""));
    (piece.strip_suffix('\n').unwrap_or(piece), rest)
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
            Content::Keyboard { .. } | Content::Typewriter(_) => Kind::Keyboard,
            Content::Drawing(_) => Kind::Drawing,
        },
        Seen::Launcher { .. } => Kind::List,
        Seen::Prompt(_) => Kind::Question,
        Seen::Lock(_) | Seen::Passcode(_) => Kind::Message,
    }
}

/// All of a text, or its two ends when it has more bytes than `most`, because names that begin the same often end in
/// another way.
fn cut<'t>(text: &'t str, most: usize, room: &'t mut Text<TEXT>) -> &'t str {
    const LEFT_OUT: &str = "…";
    if text.len() <= most {
        return text;
    }
    let end = (most - LEFT_OUT.len()) / 2;
    let start = most - LEFT_OUT.len() - end;
    let (start, end) = (text.floor_char_boundary(start), text.ceil_char_boundary(text.len() - end));
    for part in [text.get(..start), Some(LEFT_OUT), text.get(end..)] {
        room.push_all(part.unwrap_or_default());
    }
    room.as_str()
}

/// A screen as data, for `screen.look`: the answer itself, as it goes to the program. It is written while the screen says
/// it, because the screen may be another one by the time that all of it was sent.
#[derive(Clone)]
pub struct Look {
    revision: u32,
    name: Text<SHORT>,
    length: usize,
    bytes: [u8; Look::MOST],
}

impl Look {
    /// What the definitions let it have: five rows of 157 bytes, and 240 around them. Ten lines are less.
    const MOST: usize = 1040;

    /// The screen that `see` shows to whoever it is given, from this row or line on.
    pub(crate) fn of(
        revision: u32,
        says: oxi::ScreenSays,
        is_locked: bool,
        first: usize,
        see: &dyn Fn(&mut dyn Eye),
    ) -> Self {
        let mut look = Self { revision, name: Text::default(), length: 0, bytes: [0; Self::MOST] };
        let mut reader = Reader { look: &mut look, says, is_locked, first };
        see(&mut reader);
        if reader.look.length == 0 {
            // The device starts, and nothing on the display says anything.
            reader.see("", "", Seen::View(&View::new("", Content::Drawing(&|_| {}))));
        }
        look
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// Such as "infrared.learned".
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }

    /// What a program reads in it. Only the tests and the device that `oxi` plays want to know: the Flipper sends the bytes.
    pub fn lend<R>(&self, with: impl FnOnce(&oxi::Screen<'_>) -> R) -> R {
        read::screen(self.bytes(), with).expect("it was written here")
    }
}

impl Write for Look {
    fn write(&self, to: &mut Writer<'_>) {
        Kept(self.bytes()).write(to);
    }
}

impl fmt::Debug for Look {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.lend(|screen| screen.fmt(to))
    }
}

/// How a program names a row. 0 is for those that it cannot choose.
const fn node(at: usize) -> u32 {
    at as u32 + 1
}

/// Writes a [`Look`], from this row or line on.
struct Reader<'a> {
    look: &'a mut Look,
    says: oxi::ScreenSays,
    is_locked: bool,
    first: usize,
}

impl Eye for Reader<'_> {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>) {
        debug_assert!(self.look.length == 0, "two screens are on at once");
        let dot = if area.is_empty() || name.is_empty() { "" } else { "." };
        for part in [area, dot, name] {
            self.look.name.push_all(part);
        }
        let mut to = Writer::new(&mut self.look.bytes);
        to.uint32(oxi::Screen::REVISION, self.look.revision)
            .text(oxi::Screen::NAME, self.look.name.as_str(), SHORT)
            .uint32(oxi::Screen::KIND, kind(seen) as u32)
            .uint32(oxi::Screen::SAYS, self.says as u32)
            .uint32(oxi::Screen::IS_LOCKED, self.is_locked.into());
        let extent = Extent::default();
        let mut teller = Teller { to: &mut to, field: 0, first: self.first, has_rows: false, extent, filled: 0 };
        teller.field(oxi::Screen::TITLE, seen);
        teller.content(seen);
        for field in [oxi::Screen::OK, oxi::Screen::BACK, oxi::Screen::HELD] {
            teller.field(field, seen);
        }
        let length = to.finish();
        debug_assert!(length.is_some(), "{} says more than the definitions let it", self.look.name());
        self.look.length = length.unwrap_or_default();
    }
}

/// Writes what a screen says. The fields of the answer have an order of their own, so the screen says all of it once for each
/// field, and nothing has to be kept until its turn comes.
struct Teller<'t, 'b> {
    to: &'t mut Writer<'b>,
    /// The one that is written now, by its number in [`oxi::Screen`].
    field: u32,
    first: usize,
    /// It is known once the title was said. What a screen with rows says beside them is left out.
    has_rows: bool,
    /// How many lines there are, and how many of them are here.
    extent: Extent,
    filled: usize,
}

impl Teller<'_, '_> {
    fn words_in(&mut self, field: u32, words: Label<'_>) {
        let mut room = Text::EMPTY;
        let text = cut(words.text(), TEXT, &mut room);
        self.to.message(field, &oxi::Text { text, is_from_outside: words.is_from_outside() });
    }

    fn field(&mut self, field: u32, seen: Seen<'_>) {
        self.field = field;
        say(seen, Window::from(self.first), self);
    }

    /// The rows, or the lines where there are none. There are none of both in a drawing, and that is no line.
    fn content(&mut self, seen: Seen<'_>) {
        let field = if self.has_rows { oxi::Screen::ROWS } else { oxi::Screen::LINES };
        let from = self.to.open(field);
        self.field(field, seen);
        if !self.has_rows {
            let Extent { lines, before, after } = self.extent;
            self.to
                .uint32(oxi::ScreenLines::COUNT, lines as u32)
                .uint32(oxi::ScreenLines::FIRST, self.first.min(lines) as u32)
                .uint32(oxi::ScreenLines::BYTES_BEFORE, before as u32)
                .uint32(oxi::ScreenLines::BYTES_AFTER, after as u32);
        }
        self.to.close(from);
    }
}

fn action<'l>(action: Action<'l>, room: &'l mut Text<TEXT>) -> oxi::ScreenAction<'l> {
    let is_held = action.takes == Takes::Hold;
    oxi::ScreenAction { label: cut(action.label, SHORT, room), is_held, sends: action.sends }
}

impl Hears for Teller<'_, '_> {
    fn title(&mut self, title: Label<'_>) {
        if self.field == oxi::Screen::TITLE && !title.text().is_empty() {
            self.words_in(self.field, title);
        }
    }

    fn rows(&mut self, count: usize) {
        self.has_rows = true;
        if self.field == oxi::Screen::ROWS {
            self.to
                .uint32(oxi::ScreenRows::COUNT, count as u32)
                .uint32(oxi::ScreenRows::FIRST, self.first.min(count) as u32);
        }
    }

    fn row(&mut self, line: &Line<'_>) {
        // The selected one comes from wherever it is, and that one is for whoever looks for a way.
        if self.field != oxi::Screen::ROWS || line.at.wrapping_sub(self.first) >= ROWS {
            return;
        }
        let [mut name, mut value, mut label] = [Text::EMPTY; 3];
        let text = oxi::Text {
            text: cut(line.row.name.text(), TEXT, &mut name),
            // The value has no mark of its own, so the name has it for both.
            is_from_outside: line.row.name.is_from_outside() || line.value.is_from_outside(),
        };
        self.to.message(
            oxi::ScreenRows::ROWS,
            &oxi::ScreenRow {
                node: if line.is_there() { node(line.at) } else { 0 },
                text: Some(text),
                value: cut(line.value.text(), SHORT, &mut value),
                is_selected: line.is_selected,
                ok: line.row.action.map(|ok| action(ok, &mut label)),
                is_coming: line.row.is_coming,
            },
        );
    }

    /// A screen without rows says only what there is.
    fn words(&mut self, _: usize, words: Label<'_>) {
        if self.field == oxi::Screen::LINES && !words.text().is_empty() {
            self.extent.lines += 1;
            if self.extent.lines > self.first {
                self.line(0, words);
            }
        }
    }

    fn news(&mut self, words: Label<'_>) {
        self.words(0, words);
    }

    fn line(&mut self, _: usize, line: Label<'_>) {
        if self.field == oxi::Screen::LINES && self.filled < LINES {
            self.filled += 1;
            self.words_in(oxi::ScreenLines::LINES, line);
        }
    }

    fn page(&mut self, extent: Extent) {
        if self.field == oxi::Screen::LINES {
            self.extent = extent;
        }
    }

    fn does(&mut self, is_held: bool, does: Action<'_>) {
        let field = if is_held { oxi::Screen::HELD } else { oxi::Screen::OK };
        if self.field == field {
            self.to.message(field, &action(does, &mut Text::default()));
        }
    }

    fn back(&mut self, back: &str) {
        if self.field == oxi::Screen::BACK {
            self.to.text(self.field, cut(back, SHORT, &mut Text::default()), SHORT);
        }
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
}

impl Eye for Digest {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>) {
        self.add(area.as_bytes());
        self.add(name.as_bytes());
        self.add(&[kind(seen) as u8]);
        say(seen, Window::ALL, self);
    }
}

impl Hears for Digest {
    fn title(&mut self, title: Label<'_>) {
        self.add(title.text().as_bytes());
    }

    fn rows(&mut self, count: usize) {
        self.add(&count.to_le_bytes());
    }

    fn row(&mut self, line: &Line<'_>) {
        self.words(line.at, line.row.name);
        self.add(if line.is_news { &[] } else { line.value.text().as_bytes() });
        self.add(&[line.is_selected.into()]);
        match line.row.action {
            Some(action) => self.does(false, action),
            None => self.add(&[]),
        }
    }

    fn words(&mut self, at: usize, words: Label<'_>) {
        self.rows(at);
        self.title(words);
    }

    fn line(&mut self, at: usize, line: Label<'_>) {
        self.words(at, line);
    }

    fn page(&mut self, extent: Extent) {
        self.rows(extent.lines);
    }

    fn does(&mut self, _: bool, Action { label, takes, sends, commits }: Action<'_>) {
        self.back(label);
        self.add(&[takes as u8, sends.into(), commits.into()]);
    }

    fn back(&mut self, back: &str) {
        self.add(back.as_bytes());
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

/// What a [`Finder`] has to know of the rows.
struct Search {
    wanted: usize,
    selected: Option<usize>,
    is_there: bool,
    is_coming: bool,
    is_carried: bool,
}

impl Hears for Search {
    fn row(&mut self, line: &Line<'_>) {
        if line.at == self.wanted {
            (self.is_there, self.is_coming) = (line.is_there(), line.row.is_coming);
        }
        if line.is_selected {
            self.selected = Some(line.at);
            self.is_carried = matches!(line.row.detail, Detail::Carried);
        }
    }
}

impl Eye for Finder {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        let Some(wanted) = self.node.checked_sub(1).map(|at| at as usize) else { return };
        let mut found = Search { wanted, selected: None, is_there: false, is_coming: false, is_carried: false };
        say(seen, Window { rows: 1, ..Window::from(wanted) }, &mut found);
        if !found.is_there {
            return;
        }
        self.way = match found.selected {
            None if kind(seen) == oxi::ScreenKind::Pad => Key::ALL.get(wanted).copied().map(Way::Press),
            None => None,
            Some(selected) if selected == wanted => Some(if found.is_coming { Way::Coming } else { Way::Ok }),
            Some(_) if found.is_carried => None,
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
        let cut = |text: &str| std::string::String::from(cut(text, 16, &mut Text::default()));
        assert_eq!(cut("Portão da garagem 2"), "Portão…agem 2");
        assert_eq!(cut("sixteen letters!"), "sixteen letters!");
        assert!(cut(&"🐬".repeat(9)).len() <= 16);
    }

    #[test]
    fn a_long_text_is_read_whole_in_pieces() {
        let pieces = |text: &str| {
            let (mut left, mut pieces) = (text, std::vec::Vec::new());
            while !left.is_empty() {
                let (piece, rest) = piece(left);
                pieces.push(std::string::String::from(piece));
                left = rest;
            }
            pieces
        };
        let text =
            "First line\n\nA line that is much longer than what one piece of an answer has room for, ção após ção";
        assert!(pieces(text).iter().all(|piece| piece.len() <= TEXT));
        assert_eq!(pieces(text).concat(), text.replace('\n', ""));
        let endless = "é".repeat(200);
        assert_eq!(pieces(&endless).concat(), endless);
    }
}
