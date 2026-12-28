// SPDX-License-Identifier: GPL-3.0-only

//! Every screen, with what it can have in it, for the pictures.

use oxiflipper_design::{Alphabet, Keyboard, LONGEST, Line, Scroll, Text};
use oxiflipper_ibutton::{Blank, Cyfral, Dallas, Key, Metakom, Rom};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::NewNames;

use crate::{
    Began, By, Edit, End, Filling, Flaw, Ibutton, Keep, Kind, New, Offered, Part, Piece, Screen, Seen, Subject, Then,
    Typed, WINDOW, Which, Why, Window, Wrong, asked::Copied, subject::path_of,
};

const GATE: &str = "Portão";
/// As long as a person can type it.
const LONG: &str = "Chave do portão da garagem do prédio da rua das Laranjeiras 1200";

const fn rom(family: u8) -> Rom {
    Rom([family, 0x2F, 0x3A, 0x4B, 0x5C, 0, 0, 0])
}

fn ds1990() -> Key {
    Key::Dallas(Dallas::of(rom(0x01).corrected()))
}

fn ds1996() -> Key {
    Key::Dallas(Dallas::of(rom(0x0C).corrected()))
}

/// Its check is wrong.
fn broken() -> Rom {
    let mut rom = rom(0x01).corrected();
    rom.0[7] ^= 0x4E;
    rom
}

/// What another key says.
fn other(family: u8) -> Rom {
    Rom([family, 0xA0, 0x11, 0x42, 0x07, 0, 0, 0]).corrected()
}

fn new(key: Key, screen: Screen) -> Ibutton {
    Ibutton { subject: Some(Subject::New(New::Read(key))), ..Ibutton::new(Began::Read, screen) }
}

fn saved(name: &str, key: Key, screen: Screen) -> Ibutton {
    let path = path_of(name).unwrap_or_default();
    let subject = Subject::Saved { path, key: Some(key), revision: 1 };
    Ibutton { subject: Some(subject), ..Ibutton::new(Began::File, screen) }
}

fn details(lines: i32) -> Screen {
    Screen::Details { scroll: Scroll::down(lines), is_from_menu: false }
}

fn typing(text: &str, kind: Kind) -> Screen {
    let keyboard = Keyboard::new(Alphabet::Hex, 16).with_lengths(crate::lengths(kind.protocol()));
    let keyboard = keyboard.with_text(text).unwrap_or(Keyboard::new(Alphabet::Hex, 16));
    Screen::Bytes { keyboard, of: Typed::New(kind), is_meant: false }
}

type Give<'a> = &'a mut dyn FnMut(&'static str, Ibutton);

pub(crate) fn give(give: Give<'_>) {
    found(give);
    kept(give);
    copies(give);
    by_hand(give);
}

/// To read a key, and to use it.
fn found(give: Give<'_>) {
    let read = |seen| Ibutton::new(Began::Read, Screen::Read { which: Which::Any, seen });
    give("", read(Seen::Nothing));
    give("reading", read(Seen::Reading));
    give("something", read(Seen::Something));
    give("unfed", Ibutton { is_unfed: true, ..read(Seen::Nothing) });
    give("", Ibutton::new(Began::Read, Screen::Kinds { selected: 0 }));
    give("", new(Key::Dallas(Dallas::of(broken())), Screen::Unsure));

    let search = |going| Ibutton::new(Began::Pins, Screen::Search { selected: 0, going });
    give("", search(Some(None)));
    give("stopped-empty", search(None));
    give("unfed", Ibutton { is_unfed: true, ..search(Some(None)) });
    let mut several = search(Some(None));
    let roms = [rom(0x01).corrected(), broken(), other(0x0C)];
    roms.into_iter().zip([true, true, false]).for_each(|(rom, is_there)| several.devices.see(rom, is_there));
    give("several", several);
    let mut many = search(None);
    for number in 0..16 {
        many.devices.see(Rom([1, number, 0x3A, 0x4B, 0x5C, 0, 0, 0]).corrected(), number % 3 > 0);
    }
    many.screen = Screen::Search { selected: 16, going: None };
    give("stopped", many);

    give("", new(ds1990(), Screen::Found { selected: 0 }));
    give("one-of-two", Ibutton { place: (1, 2), ..new(ds1996(), Screen::Found { selected: 1 }) });
    give("typed", Ibutton { began: Began::Add, ..new(ds1990(), Screen::Found { selected: 0 }) });
    give("cyfral", new(Key::Cyfral(Cyfral([0x3A, 0x7C])), Screen::Found { selected: 0 }));
    give("", new(ds1996(), Screen::Menu { selected: 0 }));
    give("cyfral", new(Key::Cyfral(Cyfral([0x3A, 0x7C])), Screen::Menu { selected: 0 }));
    give("one-of-two", Ibutton { place: (1, 2), ..new(ds1996(), Screen::Menu { selected: 0 }) });

    give("", saved(GATE, ds1990(), Screen::Opening { then: Then::Ready }));
    give("", saved(GATE, ds1990(), Screen::Ready));
    give("long", saved(LONG, ds1990(), Screen::Ready));
    let using = || saved(GATE, ds1990(), Screen::Using { seconds: 0, is_all: false });
    give("", using());
    give("asked", Ibutton { served: 1, ..using() });
    give("crowded", Ibutton { is_crowded: true, ..using() });
    give("", saved(GATE, ds1990(), Screen::CutOff { seconds: 0, is_all: false }));
    give("", Ibutton::new(Began::File, Screen::Linked));
    let broken_file = |why| saved(GATE, ds1990(), Screen::Broken { why, is_still_there: false });
    let error = |line, flaw| Wrong { line, flaw };
    give("", broken_file(Why::File(error(4, Flaw::NotHex))));
    give("other-kind", broken_file(Why::File(error(1, Flaw::OtherKind))));
    give("newer", broken_file(Why::File(error(2, Flaw::OtherVersion(3)))));
    give("unknown", broken_file(Why::File(error(3, Flaw::Unknown))));
    give("gone", broken_file(Why::Code(ProblemCode::NotFound)));
    let fault = |error| saved(GATE, ds1990(), Screen::Fault { error, scroll: Scroll::default() });
    give("", fault(error(4, Flaw::NotHex)));
    give("missing", fault(error(3, Flaw::Missing(Text::of("Rom Data")))));
}

/// What is known of a key, and to save it.
fn kept(give: Give<'_>) {
    give("", saved(GATE, ds1990(), details(0)));
    give("end", saved(GATE, ds1996(), details(20)));
    give("wrong", new(Key::Dallas(Dallas::of(broken())), details(0)));
    give("wrong-parity", new(Key::Metakom(Metakom([0x6A, 0x11, 0x2F, 0x01])), details(0)));
    give("", saved(GATE, ds1996(), Screen::Menu { selected: 0 }));
    give("end", saved(GATE, ds1990(), Screen::Menu { selected: 5 }));

    let made = Line::of("DS1990 25-12-2026 14.32");
    let offered = |numbers| Some(Offered { made: made.clone(), numbers });
    let names = |selected, offered| Screen::Names { selected, names: NewNames::START, offered };
    give("", new(ds1990(), names(0, offered([1, 1, 1, 1]))));
    give("numbers", new(ds1990(), names(4, offered([12, 2, 1, 1]))));
    give("reading", new(ds1990(), names(0, None)));
    let keyboard = || Keyboard::new(Alphabet::File, LONGEST);
    give("", new(ds1990(), Screen::Naming { keyboard: keyboard().with_suggestion(made.as_str()) }));
    let mut taken = keyboard().with_text(GATE).unwrap_or(keyboard());
    taken.offer("Portão 2");
    give("taken", new(ds1990(), Screen::Naming { keyboard: taken }));
    let keep = || Keep::New { path: path_of(GATE).unwrap_or_default(), by: By::List };
    give("", new(ds1990(), Ibutton::keeping(keep())));
    give("", saved(GATE, ds1990(), Screen::Saved { is_new: true }));
    give("again", saved(GATE, ds1990(), Screen::Saved { is_new: false }));
    let not = |why| new(ds1990(), Screen::NotSaved { why, keep: Some(keep()) });
    give("", not(ProblemCode::Failed));
    give("in-use", not(ProblemCode::Exists));
    let edit = Keep::Edit { edit: Edit::Number { bytes: Piece::NOTHING, as_typed: true }, line: None };
    give("changed", saved(GATE, ds1996(), Screen::NotSaved { why: ProblemCode::Changed, keep: Some(edit) }));
}

/// To write to another key.
fn copies(give: Give<'_>) {
    let ready = |part, there, was_other| {
        let key = if part == Part::Number { ds1990() } else { ds1996() };
        saved(GATE, key, Screen::CopyReady { part, there, was_other })
    };
    let own = |key| if let Key::Dallas(key) = key { Some(key.rom) } else { None };
    give("", ready(Part::Number, None, false));
    give("there", ready(Part::Number, Some(other(0x01)), false));
    give("same", ready(Part::Number, own(ds1990()), false));
    give("other", ready(Part::Number, None, true));
    give("unfed", Ibutton { is_unfed: true, ..ready(Part::Number, None, false) });
    give("", ready(Part::Memory, None, false));
    give("there", ready(Part::Memory, Some(other(0x0C)), false));
    give("other-kind", ready(Part::Memory, Some(other(0x01)), false));

    let over = |screen| Ibutton { copied: Copied::over(Some(other(0x01))), ..saved(GATE, ds1990(), screen) };
    give("", over(Screen::Copying));
    let ended = |part, end| over(Screen::Ended { part, end });
    give("", ended(Part::Number, End::Copied(Blank::Rw1990_1)));
    give("same", ended(Part::Number, End::Same));
    give("no-change", ended(Part::Number, End::NoChange));
    give("no-key", ended(Part::Number, End::NoKey));
    give("unfed", Ibutton { is_unfed: true, ..ended(Part::Number, End::NoChange) });

    let filling = |is| over(Screen::Filling { done: 2048, total: 8192, is });
    give("", filling(Filling::Going));
    give("away", filling(Filling::Away));
    give("other", filling(Filling::Other));
    give("", over(Screen::Stopped { done: 2048, total: 8192 }));
    give("", ended(Part::Memory, End::MemoryCopied));
    give("no-change", ended(Part::Memory, End::NoChange));
    give("no-key", ended(Part::Memory, End::NoKey));

    let mut bytes = [0; WINDOW];
    bytes.iter_mut().zip(*b"Apto 1204, bloco B").for_each(|(place, byte)| *place = byte);
    let data = |line, from| Screen::Data { line, window: Some(Window { from, bytes }), from: None };
    give("", saved(GATE, ds1996(), data(0, 0)));
    give("end", saved(GATE, ds1996(), data(8184, 8192 - WINDOW)));
    give("reading", saved(GATE, ds1996(), Ibutton::data(0)));
}

/// To type one.
fn by_hand(give: Give<'_>) {
    let add = |screen| Ibutton::new(Began::Add, screen);
    give("", add(Ibutton::types(Kind::Ds1990)));
    give("end", add(Ibutton::types(Kind::Other)));
    give("", add(typing("01", Kind::Ds1990)));
    give("check", add(typing("012F3A4B5C0000", Kind::Ds1990)));
    for (words, number, kind) in
        [("wrong-check", "012F3A4B5C000000", Kind::Ds1990), ("wrong-parity", "6A112F01", Kind::Metakom)]
    {
        let mut area = add(typing(number, kind));
        let _ = area.warn(number);
        give(words, area);
    }
    let line = Keyboard::new(Alphabet::Hex, 16).with_lengths(&[16]).with_text("4170746F20313230");
    let keyboard = line.unwrap_or(Keyboard::new(Alphabet::Hex, 16));
    give("line", saved(GATE, ds1996(), Screen::Bytes { keyboard, of: Typed::Line(0x40), is_meant: false }));
}
