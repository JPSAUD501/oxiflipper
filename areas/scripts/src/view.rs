// SPDX-License-Identifier: GPL-3.0-only

//! The screens that a script makes. They are our pieces with its words: it says what is on them and hears what the person
//! did, and it does not say how they look.

use core::fmt::Write as _;

use oxiflipper_design::{
    About, Action, Alphabet, Canvas, Commands, Content, Detail, Dial, Dialing, Drawing, Fixture, Icon, Ink, Key,
    Keyboard, Launch, Launcher, Line, List, Message, Name, Page, Panel, Picture, Reading, Row, Scroll, Style, Text,
    Touch, Turn, Typing, View as Picturing, Weight, leap, within, wrap,
};
use oxiflipper_ui::{Both, MenuFacts, Shown, Sight, Stays, settings::Menu, words::common};

use crate::Options;
use crate::bodies::{Rows, Window};
use crate::words::{self, CHOOSE, IT_WORKS, NEW_BELOW, NO_CHOICES, NONE_HERE, RUNNING, SAVE, SAYS_NOTHING};
use crate::work::{Act, BYTES, DOTS, Found, ListOf, Press, ROWS, Screen, Shows, Side};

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
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the text in")]
pub enum Done {
    Nothing,
    Moved,
    /// The script hears of it.
    Act(Act),
    Typed(Line),
    Leaves,
}

/// 0 to 64, of which a keyboard takes the one that the bytes have.
const LENGTHS: [usize; 65] = {
    let mut all = [0; 65];
    let mut at = 0;
    while at < all.len() {
        all[at] = at;
        at += 1;
    }
    all
};

impl View {
    pub fn new(shows: Shows) -> Self {
        let body = match &shows.what {
            Screen::Printed => Body::Text(Window::end()),
            Screen::Page { at_end: true, .. } => Body::Text(Window::end()),
            Screen::Page { .. } | Screen::Message | Screen::Question(_) => Body::Text(Window::new()),
            Screen::List(..) => Body::Rows(Rows::new()),
            Screen::Text { starts, least, most, clears, is_free } => {
                let [least, most] = [*least, *most].map(usize::from);
                let empty = |alphabet| Keyboard::new(alphabet, most).with_least(least);
                // What it starts with may have a letter that no name of a file has.
                let kinds = [Alphabet::File, Alphabet::Exact].into_iter().skip(usize::from(*is_free));
                let keyboard = { kinds }.find_map(|alphabet| empty(alphabet).with_text(starts.as_str()));
                let keyboard = keyboard.unwrap_or_else(|| empty(Alphabet::Exact));
                Body::Keyboard(if *clears { keyboard.replaced() } else { keyboard })
            }
            Screen::Bytes { starts, count } => {
                let count = usize::from(*count).clamp(1, BYTES);
                let mut text = Line::default();
                starts[..count].iter().for_each(|byte| _ = write!(text, "{byte:02X}"));
                let empty = Keyboard::new(Alphabet::Hex, 2 * count).with_lengths(&LENGTHS[2 * count..=2 * count]);
                Body::Keyboard(empty.clone().with_text(text.as_str()).unwrap_or(empty))
            }
            Screen::Number { starts, least, most } => {
                let digits = [*starts, *least, *most].map(|number| number.unsigned_abs().max(1).ilog10() as usize + 1);
                let digits = digits.into_iter().max().unwrap_or(1);
                let number = starts.unsigned_abs();
                Body::Dial(Dial::new(
                    match (*least < 0, *starts < 0) {
                        (false, _) => Line::from_format(format_args!("{number:0digits$}")),
                        (true, false) => Line::from_format(format_args!("+{number:0digits$}")),
                        (true, true) => Line::from_format(format_args!("-{number:0digits$}")),
                    }
                    .as_str(),
                ))
            }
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

    pub fn show(&self, script: &str, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.shows.title.as_str();
        let title = Name(if title.is_empty() { script } else { title });
        let message = |body| Message { picture: Picture::Icon(Icon::Program), heading: "", body, progress: None };
        match (&self.shows.what, &self.body) {
            (Screen::Printed, Body::Text(window)) if window.is_empty() => {
                let message = Message { heading: sight.say(RUNNING), body: sight.say(SAYS_NOTHING), ..message("") };
                let action = Some(Action::press(sight.say(words::END)));
                let back = Some(sight.say(words::PAUSE));
                to.view("run", &Picturing { action, back, ..Picturing::new(Name(script), Content::Message(message)) });
            }
            (Screen::Printed, Body::Text(window)) => {
                let state = if window.has_news() { sight.say(NEW_BELOW) } else { "" };
                let page = Page { state, ..window.page(Reading::Columns) };
                let action = Some(Action::press(sight.say(words::END)));
                let back = Some(sight.say(words::PAUSE));
                to.view("run", &Picturing { action, back, ..Picturing::new(Name(script), Content::Page(page)) });
            }
            (Screen::Page { is_even, .. }, Body::Text(window)) => {
                let reading = if *is_even { Reading::Columns } else { Reading::Words };
                to.view("view.page", &Picturing::new(title, Content::Page(window.page(reading))));
            }
            (Screen::Message, Body::Text(window)) => {
                let message = message(self.lines(window.text()));
                to.view("view.message", &Picturing::new(title, Content::Message(message)));
            }
            (Screen::Question(answers), Body::Text(window)) => {
                let [left, action, right] =
                    answers.each_ref().map(|answer| Some(answer.as_str()).filter(|words| !words.is_empty()));
                let [left, action, right] = [left, action, right].map(|words| words.map(Action::press));
                let content = Content::Message(message(self.lines(window.text())));
                to.view("view.question", &Picturing { left, action, right, ..Picturing::new(title, content) });
            }
            (Screen::List(_, count), Body::Rows(rows)) if let Some(style) = self.style(sight.settings.look.menu) => {
                self.show_menu(style, *count, rows, to, sight);
            }
            (Screen::List(of, count), Body::Rows(rows)) => self.show_list(*of, *count, rows, title, to, sight),
            (Screen::Text { .. } | Screen::Bytes { .. }, Body::Keyboard(keyboard)) => {
                let name = if matches!(self.shows.what, Screen::Text { .. }) { "view.text" } else { "view.bytes" };
                to.view(name, &Picturing::new(title, Content::Keyboard { keyboard, words: commands(sight, SAVE) }));
            }
            (Screen::Number { least, most, .. }, Body::Dial(dial)) => {
                let note = match sight.say(Both("", "De ")) {
                    "" => Line::from_format(format_args!("{least} to {most}")),
                    from => Line::from_format(format_args!("{from}{least} a {most}")),
                };
                let number = number(dial, *least, *most);
                let note = if number.is_some() { "" } else { note.as_str() };
                let action = number.map(|_| Action::press(sight.say(SAVE)));
                let content = Content::Dial(Dialing { dial, unit: "", note });
                to.view("view.number", &Picturing { action, ..Picturing::new(title, content) });
            }
            (Screen::Wait, _) => {
                to.view("view.wait", &Picturing::new(Name(script), Content::Loading(sight.say(IT_WORKS))));
            }
            (Screen::Drawing, Body::Dots(dots)) => {
                let draw = |canvas: &mut Canvas<'_>| {
                    let Some(drawing) = Drawing::of(128, 64, dots) else { return };
                    if !canvas.is_portrait() {
                        return canvas.draw(&drawing, 0, 0);
                    }
                    // It lies as the script made it, however the device is held.
                    drawing.dots().for_each(|(x, y)| canvas.dot(63 - y, x, Ink::Dark));
                };
                to.view("view.drawing", &Picturing::new(title, Content::Drawing(&draw)));
            }
            (Screen::Panel, Body::Dots(dots)) => {
                let action = Action::at_once(sight.say(CHOOSE));
                let draw = |canvas: &mut Canvas<'_>| {
                    let Some(picture) = Drawing::of(64, 128, dots) else { return };
                    let fixtures = [Fixture::Picture { x: 0, y: 0, picture: &picture }];
                    let panel = Panel { fixtures: &fixtures, buttons: &[], selected: 0, is_pressed: false, action };
                    panel.draw(canvas);
                };
                let view = Picturing::new(title, Content::Drawing(&draw));
                to.view("view.panel", &Picturing { action: Some(action), ..view });
            }
            _ => {
                let scroll = Scroll::default();
                let page = Page::new("", &scroll);
                to.view("view.empty", &Picturing::new(title, Content::Page(page)));
            }
        }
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

    fn show_menu(&self, style: Style, count: u32, rows: &Rows, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| {
            let Some(row) = rows.get(at as u32) else { return show(Launch::new(COMES, Icon::Program).unknown()) };
            let launch = Launch::new(Name(row.name.as_str()), Icon::Program);
            let icon = row.icon.as_ref();
            match icon.and_then(|icon| Drawing::of(icon.width.into(), icon.height.into(), &icon.bits)) {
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
        title: Name<'_>,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let choose = sight.say(CHOOSE);
        let action = if of == ListOf::Buttons { Action::at_once(choose) } else { Action::press(choose) };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = rows.get(at as u32) else { return show(Row::new(COMES, action)) };
            let icon = row.icon.as_ref();
            let icon = icon.and_then(|icon| Drawing::of(icon.width.into(), icon.height.into(), &icon.bits));
            let line = Row::new(Name(row.name.as_str()), action);
            let value = row.value.as_str();
            let value = if value == COMES { COMES.into() } else { Name(value).into() };
            let line = if of == ListOf::Values { line.detail(Detail::Choice(value)) } else { line };
            let line = if row.is_apart { line.apart() } else { line };
            match &icon {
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
        let (name, content) = match of {
            ListOf::Rows => ("view.list", Content::List(list)),
            ListOf::Menu => ("view.menu", Content::List(list)),
            ListOf::Buttons => ("view.buttons", Content::Menu(list)),
            ListOf::Values => ("view.settings", Content::List(list)),
        };
        to.view(name, &Picturing::new(title, content));
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn, menu: Menu, now: u32) -> Done {
        let style = self.style(menu);
        let is_back = touch == Touch::Press(Key::Back);
        match (&self.shows.what, &mut self.body) {
            (_, Body::Keyboard(keyboard)) => match keyboard.touch(touch, is_ok, turn, now) {
                Typing::Going => Done::Moved,
                Typing::Saved => Done::Typed(Line::of(keyboard.text())),
                Typing::Left => Done::Leaves,
            },
            _ if is_back => Done::Leaves,
            (Screen::Number { least, most, .. }, Body::Dial(dial)) => {
                if is_ok {
                    return number(dial, *least, *most).map_or(Done::Nothing, |number| Done::Act(Act::Number(number)));
                }
                let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Done::Nothing };
                dial.press(key);
                Done::Moved
            }
            (Screen::List(of, count), Body::Rows(rows)) => {
                let count = *count as usize;
                let at = within(self.selected, count) as u32;
                match (of, touch) {
                    _ if count == 0 => Done::Nothing,
                    (ListOf::Buttons, _) if is_ok => Done::Act(Act::Row(at, Press::Down)),
                    (ListOf::Buttons, Touch::Hold(Key::Ok)) => Done::Act(Act::Row(at, Press::Hold)),
                    (ListOf::Buttons, Touch::Release(Key::Ok)) => Done::Act(Act::Row(at, Press::Up)),
                    (ListOf::Values, Touch::Press(Key::Left | Key::Right) | Touch::Repeat(Key::Left | Key::Right))
                    | (ListOf::Values, Touch::Press(Key::Ok)) => {
                        let Some(row) = rows.get_mut(at).filter(|row| row.values > 0) else { return Done::Nothing };
                        let is_left = matches!(touch, Touch::Press(Key::Left) | Touch::Repeat(Key::Left));
                        let step = if is_left { row.values - 1 } else { 1 };
                        row.at = (row.at + step) % row.values;
                        // Its words come from the script.
                        row.value = Text::of(COMES);
                        Done::Act(Act::Value(at, row.at))
                    }
                    _ if is_ok => Done::Act(Act::Row(at, Press::Tap)),
                    (_, Touch::Press(_) | Touch::Repeat(_)) => {
                        let selected = at as usize;
                        self.selected = style.map_or_else(
                            || leap(selected, count, touch),
                            |style| {
                                let (launch, about) = (&|_: usize, _: &mut dyn FnMut(Launch<'_>)| {}, About::default());
                                Launcher { style, count, selected, launch, open: "", empty: "", about }
                                    .step(touch, turn)
                            },
                        );
                        Done::Moved
                    }
                    _ => Done::Nothing,
                }
            }
            (Screen::Question(_), _) if is_ok => Done::Act(Act::Answer(Side::Center)),
            (Screen::Question([left, _, _]), _) if touch == Touch::Press(Key::Left) && !left.as_str().is_empty() => {
                Done::Act(Act::Answer(Side::Left))
            }
            (Screen::Question([_, _, right]), _) if touch == Touch::Press(Key::Right) && !right.as_str().is_empty() => {
                Done::Act(Act::Answer(Side::Right))
            }
            (Screen::Question(_) | Screen::Message, Body::Text(window)) => {
                let last = wrap(window.text(), WIDTH, Weight::Regular).count().saturating_sub(2);
                self.selected = match touch {
                    Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => self.selected.saturating_sub(1),
                    Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => (self.selected + 1).min(last),
                    _ => return Done::Nothing,
                };
                Done::Moved
            }
            (_, Body::Text(window)) => {
                window.touch(touch);
                Done::Moved
            }
            (what @ (Screen::Drawing | Screen::Panel), _) => {
                let place = |key| if *what == Screen::Panel { turn.upright(key) } else { turn.pressed(key) };
                Done::Act(match touch {
                    _ if is_ok => Act::Key(Key::Ok, Press::Down),
                    Touch::Press(key) => Act::Key(place(key), Press::Down),
                    Touch::Hold(key) => Act::Key(place(key), Press::Hold),
                    Touch::Repeat(key) => Act::Key(place(key), Press::Repeat),
                    Touch::Release(key) => Act::Key(place(key), Press::Up),
                    Touch::Letter(_) | Touch::Edit(_) => return Done::Nothing,
                })
            }
            _ => Done::Nothing,
        }
    }
}

/// In the place of what is on its way.
const COMES: &str = "…";

/// About what a line of a message has, in the way that is narrower.
const WIDTH: i32 = 60;

fn number(dial: &Dial, least: i32, most: i32) -> Option<i32> {
    dial.text().parse().ok().filter(|number| (least..=most).contains(number))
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
