// SPDX-License-Identifier: GPL-3.0-only

//! The screens that a script makes. They are our pieces with its words: it says what is on them and hears what the person
//! did, and it does not say how they look.

use oxiflipper_design::{
    About, Action, Alphabet, Canvas, Commands, Content, Detail, Dial, Dialing, Drawing, Fixture, Icon, Ink, Key,
    Keyboard, Launch, Launcher, Line, List, Message, Name, Page, Panel, Picture, Reading, Row, Scroll, Style, Takes,
    Text, Touch, Turn, Typing, View as Picturing, Weight, leap, within, wrap,
};
use oxiflipper_ui::{Both, MenuFacts, Shown, Sight, Stays, settings::Menu, words::common};

use crate::Options;
use crate::bodies::{Rows, Window};
use crate::words::{self, CHOOSE, IT_WORKS, NEW_BELOW, NO_CHOICES, NONE_HERE, RUNNING, SAVE, SAYS_NOTHING};
use crate::work::{Act, BYTES, DOTS, Found, ListOf, ListRow, Press, ROWS, Screen, Shows, Side};

#[derive(Stays)]
pub struct View {
    pub shows: Shows,
    body: Body,
    /// The row, or the first line of a text in sight.
    selected: usize,
}

#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put them in")]
enum Body {
    Nothing,
    Text(Window),
    Rows(Rows),
    Dots([u8; 1024]),
    Keyboard(Keyboard),
    Dial(Dial),
}

/// What came of a touch.
pub enum Done {
    Nothing,
    Moved,
    /// The script hears of it. Of a text it is [`View::typed`].
    Act(Act),
    Leaves,
}

impl View {
    pub fn new(shows: Shows) -> Self {
        let body = match &shows.what {
            Screen::Printed | Screen::Page { at_end: true, .. } => Body::Text(Window::end()),
            Screen::Page { .. } | Screen::Message | Screen::Question(_) => Body::Text(Window::new()),
            Screen::List(..) => Body::Rows(Rows::new()),
            Screen::Text { starts, least, most, clears, is_free } => {
                // What it starts with may have a letter that no name of a file has.
                let kinds: &[_] = if *is_free { &[Alphabet::Exact] } else { &[Alphabet::File, Alphabet::Exact] };
                let keyboard = keyboard(kinds, starts.as_str(), usize::from(*least), usize::from(*most));
                Body::Keyboard(if *clears { keyboard.replaced() } else { keyboard })
            }
            Screen::Bytes { starts, count } => {
                let count = usize::from(*count).clamp(1, BYTES);
                let mut text = Line::default();
                for digit in starts[..count].iter().flat_map(|byte| [byte >> 4, byte & 15]) {
                    text.push(char::from(b"0123456789ABCDEF"[usize::from(digit)]));
                }
                Body::Keyboard(keyboard(&[Alphabet::Hex], text.as_str(), 2 * count, 2 * count))
            }
            Screen::Number { starts, least, most } => Body::Dial(Dial::new(digits(*starts, *least, *most).as_str())),
            Screen::Drawing | Screen::Panel => Body::Dots([0; 1024]),
            Screen::Wait | Screen::Empty => Body::Nothing,
        };
        Self { shows, body, selected: 0 }
    }

    /// The same screen, with other things on it: what the person typed and where they are stays. Says whether it is
    /// the same.
    pub fn change(&mut self, shows: Shows) -> bool {
        let is_same = self.shows.view == shows.view
            && match (&self.shows.what, &shows.what) {
                (Screen::List(one, _), Screen::List(other, _)) => one == other,
                // What it is to begin with is another one.
                (one @ (Screen::Text { .. } | Screen::Bytes { .. } | Screen::Number { .. }), other) => one == other,
                (one, other) => core::mem::discriminant(one) == core::mem::discriminant(other),
            };
        let is_view = self.shows.view == shows.view;
        if is_same {
            self.shows = shows;
        } else {
            *self = Self::new(shows);
        }
        is_view
    }

    /// Puts what came on it.
    pub fn take(&mut self, found: Found) {
        match (found, &mut self.body) {
            (Found::Text(piece), Body::Text(window)) => window.push(piece.as_str()),
            (Found::TextEnds { from, whole }, Body::Text(window)) => window.ends(from as usize, whole as usize),
            (Found::Row(at, row), Body::Rows(rows)) => rows.put(at, row),
            (Found::Dots(from, new), Body::Dots(dots)) => {
                if let Some(place) = dots.get_mut(usize::from(from)..usize::from(from) + DOTS) {
                    place.copy_from_slice(&new);
                }
            }
            _ => {}
        }
    }

    /// The work begins again, and so do the pieces.
    pub const fn begins(&mut self) {
        if let Body::Text(window) = &mut self.body {
            window.begins();
        }
    }

    /// From which byte or row on there has to be something at hand.
    pub fn look(&self) -> u32 {
        match &self.body {
            Body::Text(window) => window.asked(),
            Body::Rows(_) => Rows::look(self.selected),
            _ => 0,
        }
    }

    /// Whether something was typed that the script did not get.
    pub const fn is_typing(&self) -> bool {
        matches!(self.body, Body::Keyboard(_) | Body::Dial(_))
    }

    /// What the script printed, while that is what the display shows.
    pub fn printed(&self) -> Option<&Window> {
        match (&self.shows.what, &self.body) {
            (Screen::Printed, Body::Text(window)) => Some(window),
            _ => None,
        }
    }

    /// What the person typed.
    pub fn typed(&self) -> &str {
        if let Body::Keyboard(keyboard) = &self.body { keyboard.text() } else { "" }
    }

    pub fn show(&self, script: &str, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let own = self.shows.title.as_str();
        let (range, top);
        let draw = |canvas: &mut Canvas<'_>| self.draw(canvas, sight.say(CHOOSE));
        // Each screen changes what it has of this one.
        let mut view =
            Picturing::new(Name(if own.is_empty() { script } else { own }), Content::Loading(sight.say(IT_WORKS)));
        let message = |heading, body| {
            Content::Message(Message { picture: Picture::Icon(Icon::Program), heading, body, progress: None })
        };
        let name = match (&self.shows.what, &self.body) {
            (Screen::Printed, Body::Text(window)) => {
                view.title = Name(script).into();
                view.action = Some(Action::press(sight.say(words::END)));
                view.back = Some(sight.say(words::PAUSE));
                let state = if window.has_news() { sight.say(NEW_BELOW) } else { "" };
                view.content = if window.is_empty() {
                    message(sight.say(RUNNING), sight.say(SAYS_NOTHING))
                } else {
                    Content::Page(Page { state, ..window.page(Reading::Columns) })
                };
                "run"
            }
            (Screen::Page { is_even, .. }, Body::Text(window)) => {
                view.content = Content::Page(window.page(if *is_even { Reading::Columns } else { Reading::Words }));
                "view.page"
            }
            (Screen::Message, Body::Text(window)) => {
                view.content = message("", self.lines(window.text()));
                "view.message"
            }
            (Screen::Question(answers), Body::Text(window)) => {
                for (place, answer) in [&mut view.left, &mut view.action, &mut view.right].into_iter().zip(answers) {
                    *place = Some(Action::press(answer.as_str())).filter(|action| !action.label.is_empty());
                }
                view.content = message("", self.lines(window.text()));
                "view.question"
            }
            (Screen::List(of, count), Body::Rows(rows)) => {
                return match self.style(sight.settings.look.menu) {
                    Some(style) => self.show_menu(style, *count, rows, to, sight),
                    None => self.show_list(*of, *count, rows, view, to, sight),
                };
            }
            (what @ (Screen::Text { .. } | Screen::Bytes { .. }), Body::Keyboard(keyboard)) => {
                view.content = Content::Keyboard { keyboard, words: commands(sight, SAVE) };
                if matches!(what, Screen::Text { .. }) { "view.text" } else { "view.bytes" }
            }
            (Screen::Number { least, most, .. }, Body::Dial(dial)) => {
                let (from, up_to) = (sight.say(Both("", "De ")), sight.say(Both("to", "a")));
                range = Line::from_format(format_args!("{from}{least} {up_to} {most}"));
                let is_in = number(dial, *least, *most).is_some();
                view.action = is_in.then(|| Action::press(sight.say(SAVE)));
                view.content = Content::Dial(Dialing { dial, unit: "", note: if is_in { "" } else { range.as_str() } });
                "view.number"
            }
            (Screen::Wait, _) => {
                view.title = Name(script).into();
                "view.wait"
            }
            (what @ (Screen::Drawing | Screen::Panel), _) => {
                view.content = Content::Drawing(&draw);
                let is_panel = matches!(what, Screen::Panel);
                view.action = is_panel.then(|| Action::at_once(sight.say(CHOOSE)));
                if is_panel { "view.panel" } else { "view.drawing" }
            }
            _ => {
                top = Scroll::default();
                view.content = Content::Page(Page::new("", &top));
                "view.empty"
            }
        };
        to.view(name, &view);
    }

    /// The text from the line that the person went to on.
    fn lines<'a>(&self, text: &'a str) -> &'a str {
        let line = wrap(text, WIDTH, Weight::Regular).nth(self.selected);
        line.map_or("", |line| &text[line.as_ptr() as usize - text.as_ptr() as usize..])
    }

    /// How the person wants menus to look, for a menu of the script and no other list of it. This is none for who has the
    /// tabs, and for a page with more names than there are rows at hand.
    fn style(&self, menu: Menu) -> Option<Style> {
        let Screen::List(ListOf::Menu, count) = self.shows.what else { return None };
        menu.style().filter(|style| *style != Style::Compact || count as usize <= ROWS)
    }

    /// The dots of a drawing or a panel. They lie as the script made them, however the device is held.
    fn draw(&self, canvas: &mut Canvas<'_>, choose: &str) {
        let Body::Dots(dots) = &self.body else { return };
        if matches!(self.shows.what, Screen::Panel) {
            let Some(picture) = Drawing::of(64, 128, dots) else { return };
            let fixtures = &[Fixture::Picture { x: 0, y: 0, picture: &picture }];
            let action = Action::at_once(choose);
            return Panel { fixtures, buttons: &[], selected: 0, is_pressed: false, action }.draw(canvas);
        }
        let Some(drawing) = Drawing::of(128, 64, dots) else { return };
        if canvas.is_portrait() {
            drawing.dots().for_each(|(x, y)| canvas.dot(63 - y, x, Ink::Dark));
        } else {
            canvas.draw(&drawing, 0, 0);
        }
    }

    fn show_menu(&self, style: Style, count: u32, rows: &Rows, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| {
            let Some(row) = rows.get(at as u32) else { return show(Launch::new(COMES, Icon::Program).unknown()) };
            let launch = Launch::new(Name(row.name.as_str()), Icon::Program);
            match picture(row) {
                Some(icon) => show(launch.picture(&icon)),
                None => show(launch),
            }
        };
        let facts = MenuFacts::of(sight);
        let launcher = Launcher {
            style,
            count: count as usize,
            selected: self.selected,
            launch: &launch,
            open: sight.say(common::OPEN),
            empty: sight.say(NONE_HERE),
            about: facts.about(sight),
        };
        to.launcher("view.menu", self.shows.title.as_str(), &launcher, sight.settings.turn);
    }

    fn show_list(
        &self,
        of: ListOf,
        count: u32,
        rows: &Rows,
        view: Picturing<'_>,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let mut action = Action::press(sight.say(CHOOSE));
        if of == ListOf::Buttons {
            action.takes = Takes::Down;
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = rows.get(at as u32) else { return show(Row::new(COMES, action)) };
            let mut line = Row::new(Name(row.name.as_str()), action);
            if of == ListOf::Values {
                let value = row.value.as_str();
                line = line.detail(Detail::Choice(if value == COMES { COMES.into() } else { Name(value).into() }));
            }
            if row.is_apart {
                line = line.apart();
            }
            match &picture(row) {
                Some(icon) => show(line.picture(icon)),
                None => show(line),
            }
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Program),
            heading: sight.say(NONE_HERE),
            body: sight.say(NO_CHOICES),
            progress: None,
        };
        let count = count as usize;
        let list = List { count, selected: within(self.selected, count), row: &row, empty: Some(empty) };
        let content = if of == ListOf::Buttons { Content::Menu(list) } else { Content::List(list) };
        let name = match of {
            ListOf::Rows => "view.list",
            ListOf::Menu => "view.menu",
            ListOf::Buttons => "view.buttons",
            ListOf::Values => "view.settings",
        };
        to.view(name, &Picturing { content, ..view });
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn, menu: Menu, now: u32) -> Done {
        if let Body::Keyboard(keyboard) = &mut self.body {
            return match keyboard.touch(touch, is_ok, turn, now) {
                Typing::Going => Done::Moved,
                Typing::Saved => Done::Act(Act::Typed),
                Typing::Left => Done::Leaves,
            };
        }
        let (key, press) = match touch {
            Touch::Press(key) => (key, Press::Down),
            Touch::Hold(key) => (key, Press::Hold),
            Touch::Repeat(key) => (key, Press::Repeat),
            Touch::Release(key) => (key, Press::Up),
            Touch::Letter(_) | Touch::Edit(_) => return Done::Nothing,
        };
        let (is_press, style) = (press == Press::Down, self.style(menu));
        let goes = is_press || press == Press::Repeat;
        match (&self.shows.what, &mut self.body) {
            _ if is_press && key == Key::Back => Done::Leaves,
            (Screen::Number { least, most, .. }, Body::Dial(dial)) => {
                if is_ok {
                    return number(dial, *least, *most).map_or(Done::Nothing, |number| Done::Act(Act::Number(number)));
                }
                if !goes {
                    return Done::Nothing;
                }
                dial.press(key);
                Done::Moved
            }
            (Screen::List(of, count), Body::Rows(rows)) => {
                let count = *count as usize;
                let selected = within(self.selected, count);
                let at = selected as u32;
                let is_aside = goes && matches!(key, Key::Left | Key::Right);
                Done::Act(match of {
                    _ if count == 0 => return Done::Nothing,
                    ListOf::Buttons if is_ok => Act::Row(at, Press::Down),
                    ListOf::Buttons if key == Key::Ok && !goes => Act::Row(at, press),
                    ListOf::Values if is_aside || is_press && key == Key::Ok => {
                        let Some(row) = rows.get_mut(at).filter(|row| row.values > 0) else { return Done::Nothing };
                        row.at = (row.at + if key == Key::Left { row.values - 1 } else { 1 }) % row.values;
                        // Its words come from the script.
                        row.value = Text::of(COMES);
                        Act::Value(at, row.at)
                    }
                    _ if is_ok => Act::Row(at, Press::Tap),
                    _ if goes => {
                        self.selected = match style {
                            Some(style) => {
                                let (launch, about) = (&|_: usize, _: &mut dyn FnMut(Launch<'_>)| {}, About::default());
                                Launcher { style, count, selected, launch, open: "", empty: "", about }
                                    .step(touch, turn)
                            }
                            None => leap(selected, count, touch),
                        };
                        return Done::Moved;
                    }
                    _ => return Done::Nothing,
                })
            }
            (Screen::Question(answers), _) if is_ok || is_press && matches!(key, Key::Left | Key::Right) => {
                let side = match key {
                    _ if is_ok => Side::Center,
                    Key::Left => Side::Left,
                    _ => Side::Right,
                };
                let is_there = is_ok || !answers[side as usize].as_str().is_empty();
                if is_there { Done::Act(Act::Answer(side)) } else { Done::Nothing }
            }
            (Screen::Question(_) | Screen::Message, Body::Text(window)) => {
                let last = wrap(window.text(), WIDTH, Weight::Regular).count().saturating_sub(2);
                self.selected = match key {
                    Key::Up if goes => self.selected.saturating_sub(1),
                    Key::Down if goes => (self.selected + 1).min(last),
                    _ => return Done::Nothing,
                };
                Done::Moved
            }
            (_, Body::Text(window)) => {
                window.touch(touch);
                Done::Moved
            }
            (what, Body::Dots(_)) => Done::Act(match *what {
                _ if is_ok => Act::Key(Key::Ok, Press::Down),
                Screen::Panel => Act::Key(turn.upright(key), press),
                _ => Act::Key(turn.pressed(key), press),
            }),
            _ => Done::Nothing,
        }
    }
}

/// In the place of what is on its way.
const COMES: &str = "…";

/// About what a line of a message has, in the way that is narrower.
const WIDTH: i32 = 60;

/// The first of these that takes this text, or the last one with nothing in it.
fn keyboard(kinds: &[Alphabet], text: &str, least: usize, most: usize) -> Keyboard {
    let mut empty = Keyboard::new(Alphabet::Exact, most);
    for kind in kinds {
        empty = Keyboard::new(*kind, most).with_least(least);
        if let Some(keyboard) = empty.clone().with_text(text) {
            return keyboard;
        }
    }
    empty
}

/// A number with as many digits as the longest of these, and a sign when one of them can have it.
fn digits(number: i32, least: i32, most: i32) -> Line {
    let mut text = Line::default();
    if least < 0 {
        text.push(if number < 0 { '-' } else { '+' });
    }
    let [number, least, most] = [number, least, most].map(i32::unsigned_abs);
    let (longest, mut place) = (number.max(least).max(most), 1);
    while longest / place > 9 {
        place *= 10;
    }
    while place > 0 {
        text.push(char::from(b'0' + (number / place % 10) as u8));
        place /= 10;
    }
    text
}

fn number(dial: &Dial, least: i32, most: i32) -> Option<i32> {
    dial.text().parse().ok().filter(|number| (least..=most).contains(number))
}

/// The one beside a row.
fn picture(row: &ListRow) -> Option<Drawing<'_>> {
    row.icon.as_ref().and_then(|icon| Drawing::of(icon.width.into(), icon.height.into(), &icon.bits))
}

pub fn commands<'a>(sight: &Sight<'_, Options>, save: Both) -> Commands<'a> {
    Commands {
        save: sight.say(save),
        space: sight.say(words::SPACE),
        erase: sight.say(words::ERASE),
        all: sight.say(words::ALL),
        taken: "",
    }
}
