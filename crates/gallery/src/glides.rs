// SPDX-License-Identifier: GPL-3.0-only

//! What moves inside each piece, step by step: a key, and every picture until all is in its place.

use oxiflipper_design::{
    Action, Alphabet, Canvas, Commands, Content, Detail, Details, Dial, Dialing, FRAME, Fact, Frame, Graph, HOLD, Icon,
    Key, Keyboard, Launch, Launcher, List, Marks, Message, Moment, Name, Page, Picture, Progress, Question, Row,
    Scroll, Style, Tabs, Touch, Trail, Turn, Typewriter, TypewriterFace, TypewriterWords, Value, View, step,
    system::Passcode,
};

/// How many pictures there are of each.
pub const MOMENTS: usize = 12;

pub struct Glide {
    pub name: &'static str,
    /// The keys, and when each one goes down, in milliseconds.
    keys: &'static [(u32, Key)],
    /// Draws what is there after so many of them.
    draw: fn(&mut Canvas<'_>, &[Key]),
}

const fn one(name: &'static str, key: &'static [(u32, Key)], draw: fn(&mut Canvas<'_>, &[Key])) -> Glide {
    Glide { name, keys: key, draw }
}

const DOWN: &[(u32, Key)] = &[(FRAME, Key::Down)];
const UP: &[(u32, Key)] = &[(FRAME, Key::Up)];
const LEFT: &[(u32, Key)] = &[(FRAME, Key::Left)];
const RIGHT: &[(u32, Key)] = &[(FRAME, Key::Right)];
const OK: &[(u32, Key)] = &[(FRAME, Key::Ok)];
/// As a key that stays down gives them.
const HELD: &[(u32, Key)] = &[(0, Key::Down), (110, Key::Down), (220, Key::Down), (330, Key::Down)];
/// There and back before it got there.
const BACK: &[(u32, Key)] = &[(FRAME, Key::Down), (3 * FRAME, Key::Up)];

pub const GLIDES: &[Glide] = &[
    one("bar", DOWN, |canvas, keys| things(canvas, keys, 0, 12)),
    one("bar-back", BACK, |canvas, keys| things(canvas, keys, 0, 12)),
    one("rows", DOWN, |canvas, keys| things(canvas, keys, 5, 12)),
    one("rows-held", HELD, |canvas, keys| things(canvas, keys, 3, 12)),
    one("rows-round", UP, |canvas, keys| things(canvas, keys, 0, 12)),
    one("row-goes", OK, |canvas, keys| things_but(canvas, 2, if keys.is_empty() { None } else { Some(2) })),
    one("row-comes", OK, |canvas, keys| things_but(canvas, 2, if keys.is_empty() { Some(2) } else { None })),
    one("question", DOWN, question),
    one("switch", OK, |canvas, keys| setting(canvas, Detail::Switch(!keys.is_empty()))),
    one("choice", RIGHT, |canvas, keys| setting(canvas, Detail::Choice(["7 days", "1 month"][keys.len()].into()))),
    one("choice-back", LEFT, |canvas, keys| setting(canvas, Detail::Choice(["100%", "90%"][keys.len()].into()))),
    one("tabs", RIGHT, tabs),
    one("number", UP, |canvas, keys| {
        let facts = [Fact::new("Mode", "Cool"), Fact { sideways: true, ..Fact::new("Fan", "High") }];
        let number = ["19°", "20°"][keys.len()];
        let value = Value { number, facts: &facts, state: "", is_off: false, sends: true, pressed: None };
        View { action: Some(Action::press("Off").sends()), ..View::new(Name("Room"), Content::Value(value)) }
            .draw(canvas);
    }),
    one("fact", RIGHT, |canvas, keys| {
        let value = ["Low", "High"][keys.len()];
        let facts = [Fact::new("Mode", "Cool"), Fact { sideways: true, ..Fact::new("Fan", value) }];
        let value = Value { number: "19°", facts: &facts, state: "", is_off: false, sends: true, pressed: None };
        View { action: Some(Action::press("Off").sends()), ..View::new(Name("Room"), Content::Value(value)) }
            .draw(canvas);
    }),
    one("dial", &[(FRAME, Key::Down), (5 * FRAME, Key::Right)], |canvas, keys| {
        let mut dial = Dial::new("433.920");
        keys.iter().for_each(|key| dial.press(*key));
        View::new("Frequency", Content::Dial(Dialing { dial: &dial, unit: "MHz", note: "" })).draw(canvas);
    }),
    one("graph", &[(FRAME, Key::Ok), (6 * FRAME, Key::Ok)], graph),
    one("progress", &[(FRAME, Key::Ok), (5 * FRAME, Key::Ok)], |canvas, keys| {
        let progress = Some(Progress::Known([20, 45, 60][keys.len()]));
        let message = Message { picture: Picture::Icon(Icon::Card), heading: "Reading", body: "", progress };
        View { back: Some("Stop"), ..View::new("Card", Content::Message(message)) }.draw(canvas);
    }),
    one("hold", &[], |canvas, _| things(canvas, &[], 1, 4)),
    one("answer-held", &[], question_held),
    one("letters", RIGHT, typing),
    one("letter-lands", OK, typing),
    one("to-the-words", LEFT, typing),
    one("typewriter", RIGHT, |canvas, keys| {
        let mut typewriter = Typewriter::new("", |_| true);
        let turn = canvas.turn();
        keys.iter().for_each(|key| _ = typewriter.touch(Touch::Press(*key), false, turn));
        let words = TypewriterWords { space: "Space", erase: "Erase", enter: "Enter", command: "Cmd" };
        View::new(Name("Computer"), Content::Typewriter(TypewriterFace::new(&typewriter, words))).draw(canvas);
    }),
    one("passcode", &[(FRAME, Key::Up), (6 * FRAME, Key::Up)], |canvas, keys| {
        Passcode {
            heading: "Passcode",
            length: 4,
            given: 1 + keys.len(),
            last: None,
            refused_for: None,
            waits: 0,
            hint: "",
        }
        .draw(canvas);
    }),
    one("details", DOWN, |canvas, keys| {
        let scroll = scrolled(keys);
        let facts = [("Kind", "Princeton"), ("Bits", "24"), ("Frequency", "433.92 MHz"), ("Key", "0x55 AA 12")];
        let facts = facts.map(|(name, value)| Fact::new(name, value));
        let facts = [facts, facts, facts].concat();
        View::new("Gate", Content::Details(Details { facts: &facts, scroll: &scroll })).draw(canvas);
    }),
    one("page", RIGHT, |canvas, keys| {
        let scroll = scrolled(keys);
        let text = "The dolphin lives in the sea. It comes up to breathe, and it leaps when it is glad. ".repeat(6);
        View::new("Story", Content::Page(Page::new(&text, &scroll))).draw(canvas);
    }),
    one("menu-list", DOWN, |canvas, keys| launcher(canvas, keys, Style::List)),
    one("menu-wii", RIGHT, |canvas, keys| launcher(canvas, keys, Style::Wii)),
    one("menu-dsi", RIGHT, |canvas, keys| launcher(canvas, keys, Style::Dsi)),
    one("menu-ps4", RIGHT, |canvas, keys| launcher(canvas, keys, Style::Ps4)),
    one("menu-vertical", DOWN, |canvas, keys| launcher(canvas, keys, Style::Vertical)),
    one("menu-c64", RIGHT, |canvas, keys| launcher(canvas, keys, Style::C64)),
    one("menu-compact", RIGHT, |canvas, keys| launcher(canvas, keys, Style::Compact)),
    one("menu-mntm", DOWN, |canvas, keys| launcher(canvas, keys, Style::Mntm)),
    one("menu-coverflow", RIGHT, |canvas, keys| launcher(canvas, keys, Style::CoverFlow)),
];

impl Glide {
    /// Every picture, one after the other.
    pub fn frames(&self, turn: Turn) -> Vec<Frame> {
        let mut trail = Trail::default();
        (0..MOMENTS as u32).map(|at| self.picture(at * FRAME, turn, Some(&mut trail))).collect()
    }

    /// The picture at this time, in milliseconds. Without a trail all of it is at rest.
    fn picture(&self, at: u32, turn: Turn, trail: Option<&mut Trail>) -> Frame {
        const BEGAN: u32 = 1_000;
        let mut went = self.keys.iter().filter(|(when, _)| *when <= at);
        let keys = went.clone().map(|(_, key)| *key).collect::<Vec<_>>();
        let last = went.next_back();
        let ok_down_for = if self.keys.is_empty() { (at * 3 / 2).min(HOLD + 1) % (HOLD + 1) } else { 0 };
        let now = BEGAN + at;
        let moment = Moment { now, age: last.map_or(at, |(when, _)| at - when), ok_down_for, ..Moment::default() };
        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, turn, moment);
        if let Some(trail) = trail {
            last.into_iter().for_each(|(when, key)| trail.press(*key, BEGAN + when));
            trail.begin(now, BEGAN, turn);
            canvas = canvas.with_trail(trail);
        }
        (self.draw)(&mut canvas, &keys);
        frame
    }
}

const NAMES: [(&str, Icon); 12] = [
    ("Gate", Icon::Gate),
    ("Badge", Icon::Badge),
    ("Television", Icon::Remote),
    ("Garage of my grandmother", Icon::Gate),
    ("Office", Icon::Card),
    ("Air", Icon::Remote),
    ("Gym", Icon::Card),
    ("Beach house", Icon::Gate),
    ("Computer", Icon::Usb),
    ("Bus card", Icon::Card),
    ("Fan", Icon::Remote),
    ("Notes", Icon::File),
];

fn things(canvas: &mut Canvas<'_>, keys: &[Key], from: usize, count: usize) {
    let selected = keys.iter().fold(from, |selected, key| step(selected, count, Touch::Press(*key)));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let (name, icon) = NAMES[at];
        show(Row::new(Name(name), Action::hold("Send").sends()).icon(icon));
    };
    View::new("Favorites", Content::List(List { count, selected, row: &row, empty: None })).draw(canvas);
}

/// All of them but one.
fn things_but(canvas: &mut Canvas<'_>, selected: usize, but: Option<usize>) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let (name, icon) = NAMES[at + usize::from(but.is_some_and(|but| at >= but))];
        show(Row::new(Name(name), Action::press("Open")).icon(icon));
    };
    let count = 8 - usize::from(but.is_some());
    View::new("Favorites", Content::List(List { count, selected, row: &row, empty: None })).draw(canvas);
}

fn ask(canvas: &mut Canvas<'_>, selected: usize) {
    let answers = [Action::press("Keep"), Action::hold("Delete")];
    let question = Question { icon: Icon::Gate, thing: Name("Gate"), words: "", by: "", answers: &answers, selected };
    View::new("Delete for good?", Content::Question(question)).draw(canvas);
}

fn question(canvas: &mut Canvas<'_>, keys: &[Key]) {
    ask(canvas, keys.len());
}

fn question_held(canvas: &mut Canvas<'_>, _: &[Key]) {
    ask(canvas, 1);
}

fn setting(canvas: &mut Canvas<'_>, detail: Detail<'_>) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at {
        0 => show(Row::new("Light", Action::press("Change")).detail(Detail::Choice("80%".into()))),
        1 => show(Row::new("Keep", Action::press("Change")).detail(detail)),
        _ => show(Row::new("Bluetooth", Action::press("Change")).detail(Detail::Switch(true))),
    };
    View::new("Settings", Content::List(List { count: 3, selected: 1, row: &row, empty: None })).draw(canvas);
}

fn tabs(canvas: &mut Canvas<'_>, keys: &[Key]) {
    let icons = [Icon::Star, Icon::Radio, Icon::Card, Icon::Settings];
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let (name, icon) = NAMES[at + keys.len() * 4];
        show(Row::new(Name(name), Action::press("Open")).icon(icon));
    };
    let title = ["Favorites", "Radio"][keys.len()];
    let list = List { count: 4, selected: 0, row: &row, empty: None };
    View { tabs: Some(Tabs { icons: &icons, selected: keys.len() }), ..View::new(title, Content::List(list)) }
        .draw(canvas);
}

fn graph(canvas: &mut Canvas<'_>, keys: &[Key]) {
    let samples: Vec<u8> = (0..40 + keys.len()).map(|at| [12, 20, 70, 85, 30, 18, 14, 60, 22][at * 5 % 9]).collect();
    let marks = Some(Marks { every: 10, since: 3 + keys.len() });
    let graph = Graph { number: "433.92", unit: "MHz", samples: &samples, threshold: 45, marks };
    View::new("Listening", Content::Graph(graph)).draw(canvas);
}

fn typing(canvas: &mut Canvas<'_>, keys: &[Key]) {
    let Moment { now, age, .. } = canvas.moment();
    let turn = canvas.turn();
    let Some(mut keyboard) = Keyboard::new(Alphabet::Name, 20).with_text("Gat") else { return };
    // On the letters, and not on the field.
    [Key::Down, Key::Right, Key::Right].iter().for_each(|key| _ = keyboard.touch(Touch::Press(*key), true, turn, 0));
    keys.iter().for_each(|key| _ = keyboard.touch(Touch::Press(*key), true, turn, now - age));
    let words = Commands { save: "Save", space: "Space", erase: "Erase", all: "All", taken: "Taken" };
    View::new("Name", Content::Keyboard { keyboard: &keyboard, words }).draw(canvas);
}

/// Every picture begins with the text as it was, so it goes the whole way each time.
fn scrolled(keys: &[Key]) -> Scroll {
    let scroll = Scroll::down(2);
    keys.iter().for_each(|key| scroll.touch(Touch::Press(*key)));
    scroll
}

fn launcher(canvas: &mut Canvas<'_>, keys: &[Key], style: Style) {
    const APPS: [(&str, Icon); 9] = [
        ("Sub-GHz", Icon::Radio),
        ("RFID", Icon::Badge),
        ("NFC", Icon::Card),
        ("Infrared", Icon::Remote),
        ("Computer", Icon::Usb),
        ("Bluetooth", Icon::Bluetooth),
        ("Files", Icon::File),
        ("Games", Icon::Mod),
        ("Settings", Icon::Settings),
    ];
    let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| show(Launch::new(APPS[at].0, APPS[at].1));
    let menu = Launcher {
        style,
        count: APPS.len(),
        selected: 3,
        launch: &launch,
        open: "Open",
        empty: "Empty",
        about: oxiflipper_design::About {
            name: "Oxi",
            level: "Level 3",
            time: "9:41",
            power: "On",
            ..Default::default()
        },
    };
    let turn = canvas.turn();
    let selected = keys.iter().fold(3, |selected, key| {
        // Down of the display, whichever way it is held.
        let key = if style == Style::Vertical && turn != Turn::Portrait { Key::Right } else { *key };
        Launcher { selected, ..menu }.step(Touch::Press(key), turn)
    });
    Launcher { selected, ..menu }.draw(canvas);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Who presses a key in the middle of it, and an agent who reads the display, get what is there and not what was.
    #[test]
    fn what_moves_says_what_it_says_at_rest_and_ends_as_the_same_dots() {
        const MOST: u32 = 1_000 / FRAME;
        for (glide, turn) in GLIDES.iter().flat_map(|glide| Turn::ALL.map(|turn| (glide, turn))) {
            let mut trail = Trail::default();
            for at in 0..=MOST {
                let moving = glide.picture(at * FRAME, turn, Some(&mut trail));
                let rest = glide.picture(at * FRAME, turn, None);
                let name = glide.name;
                assert!(moving.fit() == rest.fit() && moving.names_read() == rest.names_read(), "{name} fits at {at}");
                for key in Key::ALL {
                    assert!(moving.meaning(key) == rest.meaning(key), "{name} means the same at {at}");
                    assert!(moving.commits(key) == rest.commits(key), "{name} does the same at {at}");
                }
                assert!(at < MOST || (moving == rest && !trail.is_moving()), "{name} comes to rest");
            }
        }
    }
}
