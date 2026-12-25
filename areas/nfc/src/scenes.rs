// SPDX-License-Identifier: GPL-3.0-only

//! Every screen, and each way that it goes wrong, for the pictures and for the tests. Those that send or write are not
//! here, because only the person gets to them: the shell leaves such a screen when no key opened it.

use oxiflipper_desfire::Generation;
use oxiflipper_design::{Alphabet, Keyboard, Line, Scroll, Text};
use oxiflipper_files::{Error, Fault};
use oxiflipper_ports::NearFault;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::{Broken, Hearing, Naming};
use oxiflipper_ui::Both;
use oxiflipper_ultralight::Model;

use crate::{
    Classic, Copied, Data, Hand, InHand, Kind, Level, Lines, LogWindow, Method, Nfc, Note, Numbers, Opens, Part, Risk,
    Row, Secret, There, Uid, Unlocked, Wants, Where, Window,
    card::{Has, Secrets},
    screen::{Place, Purpose, Rows, Screen, Undoing},
};

const FIGURE: &str = "/ext/nfc/Raposa.nfc";
const LONG: &str = "/ext/nfc/Bonecos/Crachá do prédio da rua de trás, vaga 13.nfc";

const LOG: &str = "R 0.0 ms 60\nC 0.1 ms 00 04 04 02 01 00 11 03\nR 4.0 ms 1B FF FF FF FF\nC 0.1 ms 80 80\nR 2.0 ms 30 00\n\
                   C 0.1 ms 04 A1 7C 51 3D 5E 2F 80 CC 48 0F E0 F1 10 FF EE\nR 3.0 ms 30 04\n";

fn lines(all: &[(Both, &str)], data: Option<Data>) -> Lines {
    let mut lines = Lines::default();
    lines.data = data;
    all.iter().for_each(|(name, value)| lines.push(*name, format_args!("{value}")));
    lines
}

fn rows(level: Level, all: &[(&str, Note, Opens)]) -> Rows {
    let mut rows = Rows::on_row(level, 0);
    for (at, (name, note, opens)) in all.iter().enumerate() {
        rows.put(at, Row { name: Text::of(name), note: note.clone(), opens: *opens });
    }
    (rows.count, rows.is_asking) = (Some(all.len()), false);
    rows
}

fn window(start: &[u8], unit: u8, total: u32) -> Window {
    let mut window =
        Window { from: 0, total, bytes: [0; Window::ROOM], known: [0xFF; Window::ROOM / 8], unit, locked: 4 };
    for (place, byte) in window.bytes.iter_mut().zip(start) {
        *place = *byte;
    }
    // The last pages of what is on the display were not read.
    window.known[3] = 0;
    window
}

pub(crate) fn all(give: &mut dyn FnMut(&'static str, Nfc)) {
    let uid = Uid::new(&[0x04, 0xA1, 0x7C, 0x3D, 0x5E, 0x2F, 0x80]);
    let kind = Kind::Ultralight { model: Model::Ntag215, is_large: false };
    let has = Has { contents: true, secrets: Secrets::Passwords, takes_any: Some(false), ..Has::default() };
    let answers = Some(([0x44, 0x00], 0x00));
    let tag = InHand { read: 135, total: 135, has, answers, ..InHand::new(kind, uid) };
    let part = InHand { read: 130, has: Has { is_locked: true, ..has }, ..tag.clone() };
    let saved_tag = InHand { path: Some(Line::of(FIGURE)), ..tag.clone() };
    let mut with_link = saved_tag.clone();
    with_link.known.push(Both("Link", "Link"), format_args!("https://example.com/menu"));
    let changed = InHand { is_changed: true, ..saved_tag.clone() };
    let mut bank = InHand::new(Kind::Bank, Uid::new(&[0x08, 0x3C, 0x11, 0x52]));
    bank.has = Has { history: true, ..Has::default() };
    bank.known.push(Both("Number", "Número"), format_args!("4111 1111 1111 1111"));
    bank.known.push(Both("Expires", "Validade"), format_args!("08/29"));
    let transit = Kind::Desfire { generation: Some(Generation::Ev2), size: 8 };
    let transit = InHand { has: Has { contents: true, ..Has::default() }, answers, ..InHand::new(transit, uid) };
    let number = InHand { path: Some(Line::of("/ext/nfc/Trabalho.nfc")), ..transit.clone() };
    let long = InHand { path: Some(Line::of(LONG)), ..saved_tag.clone() };

    let language = oxiflipper_ui::Language::English;
    let nothing = |screen| Nfc::new(Hand::Nothing, screen, language);
    let of = |card: &InHand, screen| Nfc::new(Hand::Card(card.clone()), screen, language);
    let details = || Screen::Details { scroll: Scroll::default() };

    give("", nothing(Screen::At(Place::Home(0))));
    for (words, hearing) in [("", Hearing::Nothing), ("something", Hearing::Something), ("begins", Hearing::Begins)] {
        give(words, nothing(Screen::Read { hearing }));
    }
    let reading = |place| Screen::Reading { goes_on: false, place, done: 40, total: 135, is_over: false };
    for (words, place) in
        [("", Where::Here), ("away", Where::Away), ("another", Where::Another), ("unclear", Where::Unclear)]
    {
        give(words, nothing(reading(place)));
    }
    give("", nothing(Screen::At(Place::Kinds { of_card: false, row: 0 })));
    give("end", nothing(Screen::At(Place::Kinds { of_card: false, row: 10 })));
    give("card", of(&transit, Screen::At(Place::Kinds { of_card: true, row: 1 })));

    give("", of(&tag, Screen::At(Place::Found(0))));
    give("part", of(&part, Screen::At(Place::Found(1))));
    let stopped = InHand { was_stopped: true, read: 40, ..tag.clone() };
    give("stopped", of(&stopped, Screen::At(Place::Found(1))));
    give("bank", of(&bank, Screen::At(Place::Found(0))));
    let classic = InHand::new(Kind::Classic(Classic::K1), Uid::new(&[0x9A, 0x30, 0x11, 0x52]));
    give("", of(&classic, Screen::NotYet));
    give("", of(&tag, Screen::At(Place::More(0))));
    give("part", of(&part, Screen::At(Place::More(0))));
    give("", of(&tag, Screen::Naming { naming: Naming::on_row(0), is_known: true, saving: None }));
    let name = Line::of("Raposa");
    give("", of(&tag, Screen::Saved { name: name.clone(), problem: None }));
    for (words, code) in [("no-card", ProblemCode::NoCard), ("full", ProblemCode::Full)] {
        give(words, of(&tag, Screen::Saved { name: name.clone(), problem: Some(code) }));
    }

    give("", of(&saved_tag, Screen::At(Place::Ready)));
    give("number", of(&number, Screen::At(Place::Ready)));
    give("long", of(&long, Screen::At(Place::Ready)));
    give("", of(&with_link, details()));
    give("read", of(&part, details()));
    give("bank", of(&bank, details()));
    give("changed", of(&changed, Screen::Details { scroll: Scroll::down(3) }));
    give("", of(&saved_tag, Screen::At(Place::Edit(0))));
    give("part", of(&InHand { path: saved_tag.path.clone(), ..part.clone() }, Screen::At(Place::Edit(0))));

    let inside = |selected| Screen::Inside { selected, is_saving: false };
    give("", Nfc { frames: 12, ..of(&changed, inside(0)) });
    give("any", Nfc { frames: 12, ..of(&changed, inside(5)) });
    give("bank", of(&bank, inside(0)));
    give("read", of(&transit, inside(0)));
    let part_of = |part, lines| Screen::Part { part, lines: Some(lines), scroll: Scroll::default() };
    let technical = lines(
        &[
            (Both("Type", "Tipo"), "NTAG215"),
            (Both("UID", "UID"), "04 A1 7C 3D 5E 2F 80"),
            (Both("ATQA", "ATQA"), "00 44"),
            (Both("SAK", "SAK"), "00"),
            (Both("Version", "Versão"), "00 04 04 02 01 00 11 03"),
            (Both("Pages", "Páginas"), "135 / 135"),
        ],
        None,
    );
    give("", of(&tag, part_of(Part::Technical, technical)));
    let secrets = lines(&[(Both("Password", "Senha"), "3C 5A 91 E7"), (Both("Answer", "Resposta"), "80 80")], None);
    give("", of(&tag, part_of(Part::Secrets, secrets)));
    let file = lines(
        &[
            (Both("Type", "Tipo"), "Standard"),
            (Both("Size", "Tamanho"), "32 B"),
            (Both("Read", "Ler"), "Key 1"),
            (Both("Write", "Gravar"), "Key 2"),
        ],
        Some(Data::File(0, 1)),
    );
    give("", of(&transit, part_of(Part::File(0, 1), file)));
    let stayed = lines(&[(Both("Pages", "Páginas"), "3"), (Both("Pages", "Páginas"), "131-133")], None);
    give("stayed", of(&saved_tag, part_of(Part::Stayed, stayed)));

    let top = [
        ("Clipper", Note::Text(Text::of("90 11 F2")), Opens::Level(Level::Application(0))),
        ("F2 10 E0", Note::Text(Text::of("5")), Opens::Level(Level::Application(1))),
    ];
    give("", of(&transit, Screen::Contents(rows(Level::Top, &top))));
    let files = [
        ("File 1", Note::Text(Text::of("32 B")), Opens::Part(Part::File(0, 0))),
        ("File 2", Note::Key, Opens::Part(Part::File(0, 1))),
    ];
    give("files", of(&transit, Screen::Contents(rows(Level::Application(0), &files))));
    give("empty", of(&transit, Screen::Contents(rows(Level::Top, &[]))));
    let payments = [
        ("12/03 18:22", Note::Text(Text::of("BRL 42.90")), Opens::Part(Part::Payment(0))),
        ("11/03 09:05", Note::Text(Text::of("BRL 8.50")), Opens::Part(Part::Payment(1))),
    ];
    give("history", of(&bank, Screen::Contents(rows(Level::History, &payments))));
    give("no-history", of(&bank, Screen::Contents(rows(Level::History, &[]))));
    let start = b"\x04\xA1\x7C\x51\x3D\x5E\x2F\x80\xCC\x48\x0F\xE0\xE1\x10\x3E\x00\x03\x14\xD1\x01\x10U\x04example.com";
    let data = |is_text, window| Screen::Data { data: Data::Whole, window, scroll: Scroll::default(), is_text };
    give("", of(&tag, data(false, Some(window(start, 4, 540)))));
    give("", of(&tag, data(true, Some(window(start, 4, 540)))));
    give("empty", of(&transit, data(false, Some(window(&[], 1, 0)))));

    let log = |frames, text, saved| {
        let window = Some(LogWindow { frames, before: 0, after: 0, text: Text::of(text) });
        Screen::Log { window, scroll: Scroll::default(), is_saving: false, saved }
    };
    give("", of(&saved_tag, log(7, LOG, None)));
    give("saved", of(&saved_tag, log(7, LOG, Some(Ok(())))));
    give("no-card", of(&saved_tag, log(7, LOG, Some(Err(ProblemCode::NoCard)))));
    give("", of(&changed, Screen::At(Place::Undo(0))));
    give("", of(&saved_tag, Screen::Undoing(Undoing::Done)));
    give("failed", of(&changed, Screen::Undoing(Undoing::Failed(ProblemCode::NoCard))));

    let numbers = |selected| Screen::Numbers { selected, is_saving: false };
    give("", Nfc { draft: Some(Numbers::of(&tag)), ..of(&tag, numbers(0)) });
    let hex = |digits, text: &str| {
        let keyboard = Keyboard::new(Alphabet::Hex, digits);
        keyboard.clone().with_text(text).unwrap_or(keyboard)
    };
    let typed = Screen::Bytes { keyboard: hex(14, "04A17C3D5E2F80"), number: crate::Number::Uid };
    give("", Nfc { draft: Some(Numbers::of(&tag)), ..of(&tag, typed) });
    give("", nothing(Screen::At(Place::Add(0))));
    give("end", nothing(Screen::At(Place::Add(14))));

    let copy_ready = |there| Screen::CopyReady { there, is_looking: true };
    let there = |fits| Some(There { uid: Uid::new(&[0x04, 0xC2, 0x19, 0x7A, 0x33, 0x61, 0x3E]), fits });
    give("", of(&saved_tag, copy_ready(None)));
    give("one", of(&saved_tag, copy_ready(there(true))));
    give("another", of(&saved_tag, copy_ready(there(false))));
    give("missing", of(&part, Screen::CopyReady { there: None, is_looking: false }));
    for (words, copied) in [
        ("", Copied::Done),
        ("partly", Copied::Partly(3)),
        ("same", Copied::Same),
        ("password", Copied::Password),
        ("locked", Copied::Locked),
        ("not-taken", Copied::NotTaken),
        ("another", Copied::Another),
    ] {
        let to = There { uid, fits: true };
        let over = Screen::Copying { to, place: Where::Here, done: 135, total: 135, over: Some(copied) };
        give(words, of(&saved_tag, over));
    }

    give("", nothing(Screen::At(Place::Unlocks(0))));
    give("", of(&part, Screen::At(Place::Open(0))));
    give("ntag", Nfc { wants: Wants::Ntag, ..nothing(Screen::At(Place::Open(0))) });
    give("slix", Nfc { wants: Wants::SlixL, ..nothing(Screen::At(Place::Open(0))) });
    give("", of(&part, Screen::Password { keyboard: hex(8, "3C5A"), purpose: Purpose::Open }));
    let secret = Secret::Password([0x3C, 0x5A, 0x91, 0xE7]);
    let ready = |prepared| Screen::OpenReady { prepared, is_asking: false };
    give("wait", Nfc { wants: Wants::Ntag, ..nothing(Screen::OpenReady { prepared: None, is_asking: true }) });
    give("", of(&part, ready(Some((secret, Risk::NoLimit)))));
    let typed = Nfc { method: Method::Typed(secret), ..of(&part, ready(Some((secret, Risk::LocksAfter(7))))) };
    give("locks", typed);
    give("unknown", of(&part, ready(Some((secret, Risk::Unknown)))));
    for (words, unlocked) in [
        ("", Unlocked::All { read: 135, total: 135 }),
        ("part", Unlocked::Some { read: 133, total: 135 }),
        ("shown", Unlocked::Shown(Uid::new(&[0xE0, 0x04, 0x03, 0x50, 0x12, 0x34, 0x56, 0x78]))),
        ("already", Unlocked::Already),
        ("wrong", Unlocked::Wrong),
        ("none", Unlocked::NoPassword),
        ("another", Unlocked::Another),
    ] {
        give(words, of(&tag, Screen::Unlocked(unlocked)));
    }

    let failed = |details| Screen::Failed { fault: Some(NearFault::WrongChip), details };
    give("", nothing(failed(None)));
    give("", nothing(failed(Some(Scroll::default()))));
    let file = |screen| Nfc::new(Hand::File(Line::of(FIGURE)), screen, language);
    give("", file(Screen::Opening));
    let error = |line, fault| Broken::Inside(Error { line, fault });
    for (words, broken) in [
        ("", error(9, Fault::Missing("Pages total"))),
        ("version", error(2, Fault::OtherVersion(9))),
        ("gone", Broken::Outside(ProblemCode::NotFound)),
    ] {
        give(words, file(Screen::Broken { broken, details: None }));
    }
}
