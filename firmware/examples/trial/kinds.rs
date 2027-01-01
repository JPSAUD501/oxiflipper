// SPDX-License-Identifier: GPL-3.0-only

//! Every kind of screen there is, with the words that it is given.

use oxiflipper_design::{
    About, Action, Align, Area, Axis, Battery, Bytes, Canvas, Commands, Content, Detail, Details, Dial, Dialing, Fact,
    Found, Gauge, Graph, Icon, Ink, Journey, Keyboard, Launch, Launcher, List, Mark, Marks, Message, Name, Pad, Page,
    Picture, Progress, Question, Reading, Row, Scroll, Side, Span, Status, Style, Tabs, Toward, Typewriter,
    TypewriterFace, TypewriterWords, Value, View, Weight,
    system::{Lock, Moon, Passcode, Prompt, Who, close, draw_acting, draw_start},
};

/// What a screen says. No kind has more than four places for a text of any length.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub words: [&'a str; 4],
    /// For the kinds that take as many as there are.
    pub facts: &'a [Fact<'a>],
    pub scroll: &'a Scroll,
    pub keyboard: &'a Keyboard,
    pub typewriter: &'a Typewriter,
}

pub type Draw = fn(&mut Canvas<'_>, &Given<'_>);
pub type Kind = (&'static str, Draw);

const HOLD: Action<'static> = Action::hold("Send").sends();
const COUNT: usize = 40;
const SELECTED: usize = 20;
/// No fewer than any list shows at once.
const IN_SIGHT: usize = 12;

/// All the texts of a picture take their room together. So the selected row has the first half of a long one, and each of
/// the others has its part of what is left.
fn shared(text: &str, at: usize, selected: usize) -> &str {
    if text.len() < 5 * IN_SIGHT {
        return text;
    }
    let (first, rest) = text.split_at(text.floor_char_boundary(text.len() / 2));
    let edge = |part: usize| rest.floor_char_boundary(rest.len() * part / IN_SIGHT);
    let part = at % IN_SIGHT;
    if at == selected { first } else { &rest[edge(part)..edge(part + 1)] }
}

pub const KINDS: &[Kind] = &[
    ("list", |canvas, given| {
        let [title, name, detail, _] = given.words;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let [name, detail] = [name, detail].map(|text| shared(text, at, SELECTED));
            let row = Row::new(Name(name), if at.is_multiple_of(2) { HOLD } else { Action::press("Open") });
            show(row.icon(Icon::Radio).detail(Detail::Text(Name(detail).into())));
        };
        let marks = &[Mark::Waiting, Mark::Silent];
        let status = Status { time: "14:32", battery: battery(), marks, ..Status::default() };
        let tabs = Some(Tabs { icons: &[Icon::Radio, Icon::Star, Icon::Badge], selected: 1 });
        let list = List { count: COUNT, selected: SELECTED, row: &row, empty: None };
        View { status: Some(status), tabs, ..View::new(title, Content::List(list)) }.draw(canvas);
    }),
    ("menu", |canvas, given| {
        let [title, name, detail, _] = given.words;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let [name, detail] = [name, detail].map(|text| shared(text, at, SELECTED));
            show(Row::new(name, HOLD).detail(match at % 4 {
                0 => Detail::Choice(Name(detail).into()),
                1 => Detail::Switch(true),
                2 => Detail::Strength(3),
                _ => Detail::More,
            }));
        };
        let list = List { count: COUNT, selected: SELECTED, row: &row, empty: None };
        View::new(Name(title), Content::Menu(list)).draw(canvas);
    }),
    ("message", |canvas, given| {
        let [title, heading, body, more] = given.words;
        let message =
            Message { picture: Picture::Icon(Icon::Card), heading, body, progress: Some(Progress::Known(60)) };
        View { action: Some(HOLD), more: Some(more), ..View::new(Name(title), Content::Message(message)) }.draw(canvas);
    }),
    ("message with a number", |canvas, given| {
        let [title, number, body, back] = given.words;
        let message = Message { picture: Picture::Number(number), heading: body, body, progress: None };
        View { back: Some(back), ..View::new(title, Content::Message(message)) }.draw(canvas);
    }),
    ("invite", |canvas, given| {
        let [title, heading, body, _] = given.words;
        let message = Message { picture: Picture::Receiving(Icon::Card), heading, body, progress: None };
        View { action: Some(HOLD), ..View::new(Name(title), Content::Invite(message)) }.draw(canvas);
    }),
    ("journey", |canvas, given| {
        let [title, heading, body, _] = given.words;
        View::new(title, Content::Journey(Journey { heading, body, percent: 40 })).draw(canvas);
    }),
    ("loading", |canvas, given| View::new(given.words[0], Content::Loading(given.words[1])).draw(canvas)),
    ("question", |canvas, given| {
        let [title, thing, words, by] = given.words;
        let answers = &[Action::press("Cancel"), Action::hold("Delete")];
        let question = Question { icon: Icon::Trash, thing: Name(thing), words, by, answers, selected: 1 };
        View::new(title, Content::Question(question)).draw(canvas);
    }),
    ("found", |canvas, given| {
        let [title, thing, ..] = given.words;
        let actions = &[Action::press("Save"), HOLD, Action::press("Details")];
        let found = Found { icon: Icon::Radio, thing: Name(thing), actions, selected: 1 };
        View::new(title, Content::Found(found)).draw(canvas);
    }),
    ("pad", |canvas, given| {
        let [title, one, other, center] = given.words;
        let pad = Pad {
            vertical: Axis::Adjust(one),
            horizontal: Axis::Pair(Some(Side::repeated(one)), Some(Side::once(other))),
            center: Action::press(center).sends(),
            pressed: None,
        };
        View::new(Name(title), Content::Pad(pad)).draw(canvas);
    }),
    ("value", |canvas, given| {
        let [title, number, state, _] = given.words;
        let value = Value { number, facts: given.facts, state, is_off: false, sends: true, pressed: None };
        View { action: Some(HOLD), ..View::new(Name(title), Content::Value(value)) }.draw(canvas);
    }),
    ("dial", |canvas, given| {
        let [title, number, unit, note] = given.words;
        let dial = Dialing { dial: &Dial::new(number), unit, note };
        View { action: Some(HOLD), ..View::new(title, Content::Dial(dial)) }.draw(canvas);
    }),
    ("details", |canvas, given| {
        let details = Details { facts: given.facts, scroll: given.scroll };
        View::new(Name(given.words[0]), Content::Details(details)).draw(canvas);
    }),
    ("details that OK writes", |canvas, given| {
        let details = Details { facts: given.facts, scroll: given.scroll };
        View { action: Some(HOLD), ..View::new(Name(given.words[0]), Content::Details(details)) }.draw(canvas);
    }),
    ("page", |canvas, given| page(canvas, given, Reading::Words(given.words[1]), false)),
    ("page that OK runs", |canvas, given| page(canvas, given, Reading::Words(given.words[1]), true)),
    ("page in columns", |canvas, given| page(canvas, given, Reading::Columns(given.words[1]), false)),
    ("page of bytes", |canvas, given| {
        let text = given.words[1].as_bytes();
        let bytes = Bytes { count: 100_000, byte: &|at| text.get(at % (text.len() + 1)).copied(), name: None };
        let page = Page::of(Reading::Bytes(bytes), given.scroll);
        View::new(Name(given.words[0]), Content::Page(page)).draw(canvas);
    }),
    ("graph", |canvas, given| {
        const SAMPLES: [u8; 64] = [80; _];
        let [title, number, unit, more] = given.words;
        let marks = Some(Marks { every: 10, since: 3 });
        let graph = Graph { number, unit, samples: &SAMPLES, threshold: 45, marks };
        View { action: Some(HOLD), more: Some(more), ..View::new(title, Content::Graph(graph)) }.draw(canvas);
    }),
    ("keyboard", |canvas, given| {
        let [title, one, other, taken] = given.words;
        let words = Commands { save: one, space: other, erase: other, all: one, taken };
        View::new(title, Content::Keyboard { keyboard: given.keyboard, words }).draw(canvas);
    }),
    ("typewriter", |canvas, given| {
        let [title, one, other, enter] = given.words;
        let words = TypewriterWords { space: one, erase: other, enter, command: "Cmd" };
        View::new(Name(title), Content::Typewriter(TypewriterFace::new(given.typewriter, words))).draw(canvas);
    }),
    ("shapes", |canvas, _| shapes(canvas)),
    ("words in shapes", |canvas, given| {
        let [one, bold, inverted, even] = given.words;
        let words = [
            Span::new(one),
            Span::new(bold).weight(Weight::Bold),
            Span::new(inverted).inverted(),
            Span::new(even).weight(Weight::Even),
        ];
        canvas.bubble(canvas.area().inset(0, 4), Toward::Up, 20);
        canvas.write_spans(&words, canvas.area().inset(4, 6), Align::Center);
        let edge = Area::new(canvas.width() - 10, 0, 10, canvas.height());
        canvas.turned(edge, Toward::Right).write(one, 0, 1, Align::Left, Weight::Regular);
    }),
    ("launcher, large rows", |canvas, given| launcher(canvas, given, Style::List)),
    ("launcher, tiles", |canvas, given| launcher(canvas, given, Style::Wii)),
    ("launcher, a panel", |canvas, given| launcher(canvas, given, Style::Mntm)),
    ("launcher, covers", |canvas, given| launcher(canvas, given, Style::CoverFlow)),
    ("lock", |canvas, given| {
        let [date, note, hint, time] = given.words;
        let status = Some(Status { battery: battery(), marks: &[Mark::Connected], ..Status::default() });
        let lock = Lock {
            time,
            half: "PM",
            date,
            note,
            hint,
            is_held: true,
            status,
            behind: None,
            down_for: 200,
            tried_for: None,
            moon: Moon::default(),
        };
        lock.draw(canvas);
    }),
    ("passcode", |canvas, given| {
        let [heading, hint, ..] = given.words;
        Passcode { heading, length: 8, given: 5, last: None, refused_for: None, waits: 0, hint }.draw(canvas);
    }),
    ("prompt", |canvas, given| {
        let [name, what, no, digits] = given.words;
        Prompt { who: Who::Device { name, digits }, what, no, yes: Action::hold("Allow") }.draw(canvas);
    }),
    ("start", |canvas, _| draw_start(canvas, 1000)),
    ("a screen that closes", |canvas, _| close(canvas, 200)),
    ("a program at work", |canvas, _| draw_acting(canvas, 0)),
];

const fn battery() -> Battery {
    Battery { charge: Some(80), is_charging: false, is_limited: true, gauge: Gauge::BarAndNumber }
}

fn page(canvas: &mut Canvas<'_>, given: &Given<'_>, reading: Reading<'_>, is_run: bool) {
    let [title, text, notes, state] = given.words;
    let page = Page { notes, state, mark: Some(text.len() / 2), ..Page::of(reading, given.scroll) };
    let action = is_run.then_some(HOLD);
    View { action, ..View::new(Name(title), Content::Page(page)) }.draw(canvas);
}

/// Each kind of shape once, as large as the picture.
fn shapes(canvas: &mut Canvas<'_>) {
    let all = canvas.area();
    let (right, bottom) = (all.width - 1, all.height - 1);
    let (x, y) = (all.width / 2, all.height / 2);
    canvas.disc(x, y, 60, Ink::Flip);
    canvas.circle(x, y, 50, Ink::Flip);
    canvas.filled_triangle([(x, 0), (0, bottom), (right, bottom)], Ink::Flip);
    canvas.triangle([(0, y), (right, 0), (right, bottom)], Ink::Flip);
    canvas.round_box(all, 9, Ink::Flip);
    canvas.round_frame(all.inset(6, 6), 9, Ink::Flip);
    canvas.line((0, 0), (right, bottom), Ink::Flip);
    canvas.bubble(all.inset(20, 20), Toward::Left, 9);
    canvas.dim(all);
    canvas.scroll_bar(4, 6, 20);
    canvas.scroll_bar_across(4, 6, 20);
}

fn launcher(canvas: &mut Canvas<'_>, given: &Given<'_>, style: Style) {
    let [name, short, about, level] = given.words;
    const SELECTED: usize = 4;
    let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| {
        let [name, short] = [name, short].map(|text| shared(text, at, SELECTED));
        let icon = if at.is_multiple_of(2) { Icon::Radio } else { Icon::Card };
        show(Launch::new(Name(name), icon).short(short));
    };
    let about = About { name: about, level, time: "14:32", battery: battery(), power: "Off", memory: about };
    Launcher { style, count: 12, selected: SELECTED, launch: &launch, open: "Open", empty: "Empty", about }
        .draw(canvas);
}
