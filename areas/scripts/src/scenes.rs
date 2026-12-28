// SPDX-License-Identifier: GPL-3.0-only

//! Every screen, and each way that it goes wrong, for the pictures.

use oxiflipper_script::{Fault, Kind, Missing};

use crate::work::{DOTS, Fits, ListOf, ListRow, Refusal, Shows, Small};
use crate::*;

const PATH: &str = "/ext/apps/Scripts/clock.js";
const TEXT: &str = "// Shows the time and the date.
let eventLoop = require(\"event_loop\");
let gui = require(\"gui\");
let widget = require(\"gui/widget\");

let start = 0;
eventLoop.subscribe(eventLoop.timer(\"periodic\", 1000), function () {
    start = start + 1;
    print(\"It is\", start);
});
eventLoop.run();
";
const SAID: &str = "Looking for sensors\n0x18 answers\n0x40 answers\nTemperature: 23.5\nHumidity: 61\nPressure: 1013\n";
const ANSWER: &str = "Is the lamp on the desk the one that you want to turn off, or the one beside the bed?";

pub fn give(give: &mut dyn FnMut(&'static str, Scripts)) {
    let new = |screen, body| Scripts::new(screen, From::List, Line::of(PATH), body);
    let on_its_way = |screen| new(screen, Body::View(View::new(printed())));
    let entries = |names: &[(&str, Sort)]| {
        let mut entries = Entries::new();
        names.iter().for_each(|(name, sort)| entries.push(name, *sort));
        Body::Entries(entries)
    };
    let some = [
        ("clock.js", Sort::Program),
        ("Lamp.js", Sort::Program),
        ("Hello.txt", Sort::Types),
        ("Wi-Fi password of the living room.txt", Sort::Types),
        ("Examples", Sort::Folder),
    ];
    let list = |selected, first| Screen::List { selected, first, state: Some(Ok(())) };
    let unread = |code| new(Screen::List { selected: 0, first: First::Nothing, state: Some(Err(code)) }, Body::Nothing);

    give("", new(list(1, First::Ran), entries(&some[1..])));
    give("paused", new(list(0, First::Paused), entries(&some[1..])));
    give("ours", new(list(6, First::Nothing), entries(&some)));
    give("empty", new(list(0, First::Nothing), entries(&[])));
    let name = |at: usize| Line::from_format(format_args!("Script {at:02}.js"));
    let mut many = Entries::new();
    (0..90).for_each(|at| many.push(name(at).as_str(), Sort::Program));
    give("too-many", new(list(80, First::Nothing), Body::Entries(many)));
    let inside = Scripts { folder: Way::of("Examples"), ..new(list(0, First::Nothing), entries(&some[..1])) };
    give("folder", inside);
    give("opening", new(Scripts::list(0), Body::Nothing));
    give("not-read", unread(ProblemCode::Failed));
    let managed = Scripts { from: From::Manage, ..new(list(2, First::Nothing), entries(&some)) };
    give("", managed);
    give("", new(Screen::Item { selected: 0 }, Body::Nothing));
    give("copy", new(Screen::Item { selected: 1 }, Body::Nothing));
    let types = Line::of("/ext/badusb/Hello.txt");
    give("types", Scripts::new(Screen::Item { selected: 1 }, From::Manage, types, Body::Nothing));
    give("", new(Screen::Copies, Body::Nothing));

    let text = |text| Body::Text(Window::of(text, Scroll::default()));
    let mut uses = new(Screen::Script, text(TEXT));
    give("", new(Screen::Script, text(TEXT)));
    uses.run.uses = Uses::default().with(Use::Radio).with(Use::Power).with(Use::Files);
    give("uses", uses);
    let mut types = new(Screen::Script, text(TEXT));
    types.run.uses = Uses::default().with(Use::Typing).with(Use::Beacon).with(Use::Unsaid);
    give("types", types);
    give("empty", new(Screen::Script, text("")));
    give("opening", new(Screen::Script, Body::Text(Window::new())));
    let waits = |is_ending| Screen::Waits { other: Line::of("/ext/apps/Scripts/Lamp.js"), is_ending };
    give("", new(waits(false), Body::Nothing));
    give("", new(waits(true), Body::Nothing));

    for (words, details, fits) in [
        ("newer", "newer", Fits::Newer(1, 2)),
        ("older", "older", Fits::Older(0, 1)),
        ("lacks", "lacks", Fits::Lacks(Text::of("gui-widget-extras-2"))),
    ] {
        give(words, on_its_way(Screen::DoesNotFit(fits.clone())));
        give(details, on_its_way(Screen::FitDetails(fits, Scroll::default())));
    }

    let ended = |line, has_printed| Screen::Ended { line, has_printed };
    let is_paused = Screen::Paused { selected: 0, is_ending: false };
    give("", on_its_way(is_paused));
    let hears = Screen::Paused { selected: 0, is_ending: false };
    give("before", Scripts { hears_back: true, ..on_its_way(hears) });
    give("", new(ended(None, false), Body::Nothing));
    give("printed", new(ended(None, true), text(SAID)));
    give("", new(ended(Some(12), false), Body::Nothing));
    give("printed", new(ended(Some(12), true), text(SAID)));
    let picks = Screen::Picks { folder: Line::of("/ext/nfc"), files: Text::of(".nfc") };
    give("", on_its_way(picks));

    failures(give);
    views(give);

    let tried = |window| Body::Tried(Tried { window, lines: Lines::default(), wrong: None });
    let keyboard = || Keyboard::new(Alphabet::Exact, 64);
    give("", new(Screen::Try, Body::Typing(keyboard(), Lines::default())));
    let line = keyboard().with_text("print(6 * 7)").unwrap_or_else(keyboard);
    give("line", new(Screen::Try, Body::Typing(line, Lines::default())));
    give("", new(Screen::Tried { is_over: false }, tried(Window::new())));
    give("", new(Screen::Tried { is_over: true }, tried(Window::of("42\n", Scroll::default()))));
    give("nothing", new(Screen::Tried { is_over: true }, tried(Window::of("", Scroll::default()))));
    let failed = Body::Tried(Tried {
        window: Window::of("", Scroll::default()),
        lines: Lines::default(),
        wrong: Some((Fault::NotDefined, Text::of("prin"))),
    });
    give("wrong", new(Screen::Tried { is_over: true }, failed));

    let mut sends = new(Screen::TrySends(Scroll::default()), Body::Nothing);
    sends.run.typed = Line::of("radio.transmitFile(\"/ext/subghz/gate.sub\")");
    sends.run.uses = engine::uses_of(sends.run.typed.as_str(), Uses::default());
    give("", sends);
    let mut lines = Lines::default();
    ["let a = 6", "a * 7", "print(a, \"lamps\")"].into_iter().for_each(|line| lines.push(line));
    give("", new(Screen::Lines { selected: 1 }, Body::Lines(lines)));

    let mut changed = new(Screen::Running, Body::Nothing);
    changed.run.is_new = false;
    _ = changed.fail(ProblemCode::Changed);
    give("place", changed);
    for (words, code) in [("gone", ProblemCode::NotFound), ("", ProblemCode::Failed)] {
        let mut area = new(Screen::Script, Body::Nothing);
        _ = area.fail(code);
        give(words, area);
    }
}

fn wrong(why: Fault, about: &str, line: u32) -> Wrong {
    let at = |line| Place { line, file: Text::of("clock.js") };
    let mut callers: [Place; Wrong::CALLERS] = Default::default();
    callers[0] = at(18);
    let about = Text::of(about);
    Wrong { why, about, at: at(line), callers, line, is_early: false, room: 9216, has_printed: true }
}

fn failures(give: &mut dyn FnMut(&'static str, Scripts)) {
    let new = |screen, wrong, window| Scripts::new(screen, From::List, Line::of(PATH), Body::Report(wrong, window));
    let given = Fault::WrongArgument { index: 1, wanted: Kind::Number, given: Kind::Text };
    for (words, why, about) in [
        ("", Fault::NotDefined, "speed"),
        ("language", Fault::Unsupported(Missing::Eval), "eval"),
        ("memory", Fault::Memory, ""),
        ("value", given, ""),
        ("died", Fault::Died, "No sensor on the pins 15 and 16"),
        ("thrown", Fault::Thrown, "Error: the lamp does not answer"),
        ("const", Fault::Constant, "lamp"),
        ("unsaid", Refusal::Unsaid.fault(), "subghz"),
        ("engine", Refusal::NoEngineFile.fault(), "lists.js"),
        ("module", Refusal::NoModule.fault(), "gui/dialgo"),
        ("later", Refusal::Later.fault(), "vgm"),
        ("limit", Refusal::RegionLimit(12).fault(), "/ext/subghz/gate.sub"),
        ("property", Refusal::NoProperty.fault(), "heading"),
        ("picture", Refusal::NoPicture.fault(), "Dolphin_9x9"),
    ] {
        give(words, new(Screen::Failed, wrong(why, about, 7), None));
    }
    let early = Wrong { is_early: true, ..wrong(Fault::Syntax, "function (", 7) };
    give("syntax", new(Screen::Failed, early, None));
    let nowhere = Wrong { is_early: true, ..wrong(Fault::TooLarge, "", 0) };
    give("no-line", new(Screen::Failed, nowhere, None));

    let details = |byte| Screen::Details(Scroll::at(byte));
    give("", new(details(0), wrong(given, "delay", 7), None));
    let printed = Some(Window::of(SAID, Scroll::default()));
    give("", new(Screen::Printed, wrong(given, "", 7), printed));
    let line = TEXT.match_indices('\n').nth(5).map_or(0, |(at, _)| at + 1);
    let mut there = new(Screen::LineOf, wrong(given, "", 7), Some(Window::of(TEXT, Scroll::at(line))));
    there.run.look = line as u32;
    give("", there);
}

fn views(give: &mut dyn FnMut(&'static str, Scripts)) {
    use work::Screen as Shown;

    let view = |title: &str, what| View::new(Shows { view: 1, title: Text::of(title), what });
    let new = |view| Scripts::new(Screen::Running, From::List, Line::of(PATH), Body::View(view));
    let with = |mut view: View, text: &str| {
        for piece in [Some(text)].into_iter().flatten() {
            view.take(Found::Text(Text::of(piece)));
        }
        let whole = text.len() as u32;
        view.take(Found::TextEnds { from: 0, whole });
        new(view)
    };

    give("reading", Scripts { read: Some(40), ..new(View::new(printed())) });
    give("quiet", new(View::new(printed())));
    give("printed", with(View::new(printed()), SAID));
    let page = |is_even| view("About this lamp", Shown::Page { is_even, at_end: false });
    give("", with(page(false), "It is in the living room, and it takes three seconds to go out.\n\nHold the button."));
    give("even", with(page(true), "00: 04 A1 B2 C3\n04: D4 11 22 80\n08: 44 48 00 00\n0C: E1 10 12 00\n"));
    give("", with(view("Lamp", Shown::Message), "It is off now"));
    give("long", with(view("Lamp", Shown::Message), ANSWER));
    let answers = |all: [&str; 3]| Shown::Question(all.map(Text::of));
    give("", with(view("Which one?", answers(["Desk", "Both", "Bed"])), ANSWER));
    give("one", with(view("Lamp", answers(["", "Well", ""])), "It is off now"));

    let rows = |title: &str, of, all: &[(&str, &str)], icon| {
        let mut view = view(title, Shown::List(of, all.len() as u32));
        for (at, (name, value)) in all.iter().enumerate() {
            let is_apart = of == ListOf::Buttons && at == 2;
            let row = ListRow { name: Text::of(name), value: Text::of(value), at: 0, values: 3, icon, is_apart };
            view.take(Found::Row(at as u32, row));
        }
        new(view)
    };
    let names = [("Living room", "Warm"), ("Kitchen", "Cold"), ("Bedroom", "Off"), ("The one in the garden", "Warm")];
    give("", rows("Lamps", ListOf::Rows, &names, None));
    give("empty", rows("Lamps", ListOf::Rows, &[], None));
    give("coming", new(view("Lamps", Shown::List(ListOf::Rows, 40))));
    let mut bits = [0; 32];
    bits[..10].copy_from_slice(&[0x18, 0x3c, 0x7e, 0xff, 0xff, 0x7e, 0x3c, 0x18, 0x18, 0x18]);
    give("", rows("Lamps", ListOf::Menu, &names, Some(Small { width: 8, height: 10, bits })));
    give("", rows("Lamp", ListOf::Buttons, &[("On", ""), ("Off", ""), ("Brighter", ""), ("Darker", "")], None));
    give("", rows("Colors", ListOf::Values, &names, None));

    let text = |starts: &str, least, clears| {
        let starts = Line::of(starts);
        view("Name of the lamp", Shown::Text { starts, least, most: 32, clears, is_free: true })
    };
    give("", new(text("Kitchen", 1, false)));
    give("first-letter-clears", new(text("Kitchen", 1, true)));
    give("empty", new(text("", 4, false)));
    let mut starts = [0; work::BYTES];
    starts[..4].copy_from_slice(&[0x04, 0xa1, 0xb2, 0xc3]);
    give("", new(view("Address", Shown::Bytes { starts, count: 4 })));
    give("", new(view("Minutes", Shown::Number { starts: 15, least: 0, most: 120 })));
    give("out", new(view("Minutes", Shown::Number { starts: 150, least: -20, most: 120 })));
    give("", new(view("", Shown::Wait)));
    give("", new(view("", Shown::Empty)));

    let drawn = |what, dots: &[u8; 1024]| {
        let mut view = view("", what);
        for (at, part) in dots.as_chunks::<DOTS>().0.iter().enumerate() {
            view.take(Found::Dots((at * DOTS) as u16, *part));
        }
        new(view)
    };
    let dots = |width: usize, is_dark: &dyn Fn(usize, usize) -> bool| {
        let mut dots = [0; 1024];
        for (x, y) in (0..8192).map(|at| (at % width, at / width)).filter(|(x, y)| is_dark(*x, *y)) {
            dots[(y * width + x) / 8] |= 1 << (x % 8);
        }
        dots
    };
    let rings = |x: usize, y: usize| {
        let far = x.abs_diff(64).pow(2) + y.abs_diff(32).pow(2);
        (22 * 22..26 * 26).contains(&far) || far < 8 * 8
    };
    give("", drawn(Shown::Drawing, &dots(128, &rings)));
    let buttons = |x: usize, y: usize| {
        let (x, y) = (x % 32, y % 32);
        let is_edge = matches!(x, 4 | 27) && (4..28).contains(&y) || matches!(y, 4 | 27) && (4..28).contains(&x);
        is_edge || (12..20).contains(&x) && (12..20).contains(&y)
    };
    give("", drawn(Shown::Panel, &dots(64, &buttons)));
}
