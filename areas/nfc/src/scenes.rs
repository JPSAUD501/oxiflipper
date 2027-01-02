// SPDX-License-Identifier: GPL-3.0-only

//! Every screen, and each way that it goes wrong, for the pictures and for the tests. Those that send or write are here
//! too, and do neither: nobody does the work of a scene.

use oxiflipper_desfire::Generation;
use oxiflipper_design::{Alphabet, Keyboard, Line, Scroll, Text};
use oxiflipper_files::{Error, Fault};
use oxiflipper_known_cards::{Currency, Date, Moment, Money, Time, lists::List};
use oxiflipper_ports::NearFault;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::{Broken, Hearing, Naming, Reader};
use oxiflipper_ultralight::{Model, Outcome};

use crate::{
    Answers, Called, Classic, Commands, Copied, Data, Exchange, Fact, Hand, Home, How, InHand, Kind, Level, Lines,
    LogWindow, Method, Name, Nfc, Note, Numbers, Opening, Opens, Paged, Part, Risk, Row, Secret, Style, Talked, Term,
    There, Uid, Unlocked, Value, Wants, What, Where, Window, Word, Written,
    card::{Felica, Has, Lacks, Secrets},
    screen::{Place, Purpose, Rows, SaveLog, Screen, Then, Undoing},
};

const FIGURE: &str = "/ext/nfc/Raposa.nfc";
const LONG: &str = "/ext/nfc/Bonecos/Crachá do prédio da rua de trás, vaga 13.nfc";

const LOG: &str = "R 0.0 ms 60\nC 0.1 ms 00 04 04 02 01 00 11 03\nR 4.0 ms 1B FF FF FF FF\nC 0.1 ms 80 80\nR 2.0 ms 30 00\n\
                   C 0.1 ms 04 A1 7C 51 3D 5E 2F 80 CC 48 0F E0 F1 10 FF EE\nR 3.0 ms 30 04\n";

fn lines<N: Into<Name> + Copy>(all: &[(N, &str)], data: Option<Data>) -> Lines {
    let mut lines = Lines::default();
    lines.opens = data.map(Opens::Data);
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
    with_link.known.push(Fact { what: What::Link, value: "https://example.com/menu".into() });
    let changed = InHand { is_changed: true, ..saved_tag.clone() };
    let mut bank = InHand::new(Kind::Bank, Uid::new(&[0x08, 0x3C, 0x11, 0x52]));
    (bank.known.has_uses, bank.known.has_more) = (true, true);
    bank.known.push(Fact { what: What::Number, value: "4111 1111 1111 1111".into() });
    bank.known.push(Fact { what: What::Expires, value: Value::Month(2029, 8) });
    bank.known.push(Fact { what: What::App, value: "A0 00 00 00 03 10 10".into() });
    let mut bank_alone = bank.clone();
    bank_alone.known.missing.add(List::Applications);
    let transit = Kind::Desfire { generation: Some(Generation::Ev2), size: 8 };
    let transit = InHand { has: Has { contents: true, ..Has::default() }, answers, ..InHand::new(transit, uid) };
    let number = InHand { path: Some(Line::of("/ext/nfc/Trabalho.nfc")), ..transit.clone() };
    let long = InHand { path: Some(Line::of(LONG)), ..saved_tag.clone() };

    let lite = InHand { has: Has { contents: true, ..Has::default() }, ..InHand::new(Kind::Felica(Felica::Lite), uid) };
    let mut clipper = InHand { path: None, ..transit.clone() };
    let day = |day, hour, minute| Moment {
        date: Date { year: 2026, month: 12, day },
        time: Time { hour, minute, second: 0 },
    };
    clipper.known.name = Some(Called::Own(Text::of("Clipper")));
    (clipper.known.has_more, clipper.known.has_tickets, clipper.known.has_uses) = (true, true, true);
    let money = |amount| Value::Money(Money { amount, currency: Currency::UsDollar });
    clipper.known.push(Fact { what: What::Balance, value: money(1250) });
    clipper.known.push(Fact { what: What::LastUse, value: day(24, 18, 5).into() });
    clipper.known.push(Fact { what: What::Serial, value: 1_205_516_743_u32.into() });
    let style = Style::plain(oxiflipper_ui::Language::English);
    clipper.title = clipper.known.title(style);
    let saved_clipper = InHand { path: Some(Line::of("/ext/nfc/Viagem.nfc")), ..clipper.clone() };

    let nothing = |screen| Nfc::new(Hand::Nothing, screen, style);
    let of = |card: &InHand, screen| Nfc::new(Hand::Card(card.clone()), screen, style);
    let details = || Screen::Details { scroll: Scroll::default() };

    give("", nothing(Screen::At(Place::Home(Home::Read))));
    give("waiting", of(&tag, Screen::At(Place::Home(Home::Waiting))));
    give("waits", of(&clipper, Screen::At(Place::Home(Home::Read))));
    give("", of(&tag, Screen::At(Place::Losing(Then::ReadAgain, 0))));
    for (words, hearing) in [("", Hearing::Nothing), ("something", Hearing::Something), ("begins", Hearing::Begins)] {
        give(words, nothing(Screen::Read { hearing, scanned: None }));
    }
    let reading = |place| Screen::Reading { goes_on: false, place, done: 40, total: 135, is_over: false };
    for (words, place) in
        [("", Where::Here), ("away", Where::Away), ("another", Where::Another), ("unclear", Where::Unclear)]
    {
        give(words, nothing(reading(place)));
    }
    give("", nothing(Screen::At(Place::Kinds { of_card: false, row: 0 })));
    give("card", of(&transit, Screen::At(Place::Kinds { of_card: true, row: 1 })));

    give("", of(&tag, Screen::At(Place::Found(0))));
    give("part", of(&part, Screen::At(Place::Found(1))));
    let stopped = InHand { was_stopped: true, read: 40, ..tag.clone() };
    give("stopped", of(&stopped, Screen::At(Place::Found(1))));
    give("bank", of(&bank, Screen::At(Place::Found(0))));
    give("known", of(&clipper, Screen::At(Place::Found(0))));
    let mut cut = InHand { lacks: Lacks::Room, ..InHand::new(Kind::Type4, uid) };
    cut.known.push(Fact { what: What::Rest, value: Word::NoRoom.into() });
    cut.known.push(Fact { what: What::Link, value: "https://example.com/menu".into() });
    give("cut", of(&cut, Screen::At(Place::Found(0))));
    let classic = InHand::new(Kind::Classic(Classic::K1), Uid::new(&[0x9A, 0x30, 0x11, 0x52]));
    give("", of(&classic, Screen::NotYet));
    give("", of(&tag, Screen::At(Place::More(0))));
    give("part", of(&part, Screen::At(Place::More(0))));
    give(
        "",
        of(
            &tag,
            Screen::Naming { naming: Naming::on_row(0, "NTAG215 25-12-2026 14.32"), is_known: true, saving: None },
        ),
    );
    let name = Line::of("Raposa");
    give("", of(&tag, Screen::Saved { name: name.clone(), problem: None }));
    give("", of(&tag, Screen::Saved { name: name.clone(), problem: Some(ProblemCode::Exists) }));

    give("", of(&saved_tag, Screen::At(Place::Ready)));
    give("number", of(&number, Screen::At(Place::Ready)));
    give("long", of(&long, Screen::At(Place::Ready)));
    let log = LogWindow { frames: 7, before: 0, after: 0, text: Text::of(LOG) };
    let using = |reader, wrote| {
        let log = log.clone();
        Screen::Use { reader, wrote, log, shown: None, ends_after: 0, seconds: 0 }
    };
    give("", of(&saved_tag, using(Reader::Unknown, false)));
    give("number", of(&number, using(Reader::Unknown, false)));
    give("near", of(&saved_tag, using(Reader::Near, false)));
    give("asked", of(&saved_tag, using(Reader::Asked, false)));
    give("wrote", of(&saved_tag, using(Reader::Asked, true)));
    give("long", of(&long, using(Reader::Asked, false)));
    let shown = Some(Scroll::default());
    let said = Screen::Use { reader: Reader::Asked, wrote: false, log: log.clone(), shown, ends_after: 0, seconds: 0 };
    give("", of(&saved_tag, said));
    give("", of(&with_link, details()));
    give("read", of(&part, details()));
    give("cut", of(&cut, details()));
    give("bank", of(&bank, details()));
    give("known", of(&saved_clipper, details()));
    give("no-list", of(&bank_alone, Screen::Details { scroll: Scroll::down(20) }));
    give("changed", of(&changed, Screen::Details { scroll: Scroll::down(3) }));
    give("", of(&saved_tag, Screen::At(Place::Edit(0))));
    give("part", of(&InHand { path: saved_tag.path.clone(), ..part.clone() }, Screen::At(Place::Edit(0))));
    give("known", of(&saved_clipper, Screen::At(Place::Edit(0))));

    let inside = |selected| Screen::Inside { selected, is_saving: false };
    give("", Nfc { frames: 12, ..of(&changed, inside(0)) });
    give("any", of(&changed, inside(4)));
    give("bank", of(&bank, inside(0)));
    give("known", of(&clipper, inside(0)));
    give("read", of(&transit, inside(0)));
    let part_of = |part, lines| Screen::Part { part, lines, is_asking: false, scroll: Scroll::default() };
    let technical = lines(
        &[
            (Term::Standard, "ISO 14443-3A"),
            (Term::Atqa, "44 00"),
            (Term::Sak, "00"),
            (Term::Memory, "540 bytes"),
            (Term::Protected, "6"),
            (Term::Version, "00 04 04 02 01 00 11 03"),
            (Term::Signature, "Right, of NXP"),
            (Term::SignatureSays, "NXP made a tag with this number"),
            (Term::SignatureIsSilent, "If this is that tag, or who wrote in it"),
        ],
        None,
    );
    let signature =
        Screen::Part { part: Part::Technical, lines: technical.clone(), is_asking: false, scroll: Scroll::down(20) };
    give("", of(&tag, part_of(Part::Technical, technical)));
    give("signature", of(&tag, signature));
    let known = lines(
        &[
            (What::LastUse, "24/12/2026 18:05"),
            (What::Serial, "1205516743"),
            (What::Terminal, "0101"),
            (What::Count, "321"),
        ],
        None,
    );
    give("", of(&clipper, part_of(Part::Known, known)));
    let trip = lines(
        &[
            (What::Operator, "BART"),
            (What::At, "24/12/2026 18:05"),
            (What::On, "Embarcadero"),
            (What::Off, "Balboa Park"),
        ],
        None,
    );
    give("trip", of(&clipper, part_of(Part::Use(0), trip)));
    let block = lines(
        &[
            (Term::Data, "10 04 01 00 0D 00 00 00 00 00 01 00 23 00 00 46"),
            (Term::Flags, "00 00"),
            (Term::Reads, "Anyone"),
            (Term::Writes, "Needs a key"),
        ],
        None,
    );
    give("block", of(&lite, part_of(Part::Block(0), block)));
    let secrets = lines(&[(Term::Password, "3C 5A 91 E7"), (Term::Answer, "80 80")], None);
    give("", of(&tag, part_of(Part::Secrets, secrets)));
    let file = lines(
        &[(Term::Type, "Data"), (Term::Size, "32 bytes"), (Term::Reads, "Key 1"), (Term::Writes, "Key 2")],
        Some(Data::File(0, 1)),
    );
    give("", of(&transit, part_of(Part::File(0, 1), file)));
    let stayed = lines(&[(Term::Page, "3: Read only"), (Term::Page, "131-133: Read only")], None);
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
    let blocks = [
        ("All of it", Note::None, Opens::Data(Data::Whole)),
        ("S_PAD0", Note::None, Opens::Part(Part::Block(0))),
        ("CRC_CHECK", Note::Key, Opens::Part(Part::Block(27))),
    ];
    give("blocks", of(&lite, Screen::Contents(rows(Level::Top, &blocks))));
    let records = [
        ("Record 1", Note::Text(Text::of("01 A0 7F 00…")), Opens::Data(Data::Record(0, 1, 0))),
        ("Record 2", Note::Text(Text::of("02 A0 7F 00…")), Opens::Data(Data::Record(0, 1, 1))),
    ];
    give("records", of(&transit, Screen::Contents(rows(Level::Records(0, 1), &records))));
    let payments = [
        ("42.90", Note::Text(Text::of("12/03/2026")), Opens::Part(Part::Use(0))),
        ("8.50", Note::Text(Text::of("11/03/2026")), Opens::Part(Part::Use(1))),
    ];
    give("history", of(&bank, Screen::Contents(rows(Level::History, &payments))));
    let trips = [
        ("BART", Note::Text(Text::of("24/12/2026")), Opens::Part(Part::Use(0))),
        ("Muni", Note::Text(Text::of("23/12/2026")), Opens::Part(Part::Use(1))),
    ];
    give("trips", of(&clipper, Screen::Contents(rows(Level::History, &trips))));
    let tickets = [
        ("Navigo Mois", Note::Text(Text::of("31/12/2026")), Opens::Part(Part::Ticket(0))),
        ("Tickets T+ (Réduit)", Note::None, Opens::Part(Part::Ticket(1))),
    ];
    give("tickets", of(&clipper, Screen::Contents(rows(Level::Tickets, &tickets))));
    let start = b"\x04\xA1\x7C\x51\x3D\x5E\x2F\x80\xCC\x48\x0F\xE0\xE1\x10\x3E\x00\x03\x14\xD1\x01\x10U\x04example.com";
    let data = |is_text, window| Screen::Data { data: Data::Whole, window, scroll: Scroll::default(), is_text };
    give("", of(&tag, data(false, Some(window(start, 4, 540)))));
    give("", of(&tag, data(true, Some(window(start, 4, 540)))));
    give("empty", of(&transit, data(false, Some(window(&[], 1, 0)))));
    give("lite", of(&lite, data(false, Some(window(&[0x10, 0x04, 0x01], 16, 448)))));

    give("", of(&saved_tag, Screen::Log { window: Some(log), scroll: Scroll::default() }));
    give("", of(&saved_tag, Screen::SaveLog(SaveLog::Asked)));
    give("done", of(&saved_tag, Screen::SaveLog(SaveLog::Done)));
    give("failed", of(&saved_tag, Screen::SaveLog(SaveLog::Failed(ProblemCode::Exists))));
    give("", of(&changed, Screen::At(Place::Undo(0))));
    give("", of(&saved_tag, Screen::Undoing(Undoing::Done)));
    give("failed", of(&changed, Screen::Undoing(Undoing::Failed(ProblemCode::NotFound))));

    let numbers = |selected| Screen::Numbers { selected, is_saving: false };
    give("", Nfc { draft: Some(Numbers::of(&tag)), ..of(&tag, numbers(0)) });
    let hex = |digits, text: &str| {
        let keyboard = Keyboard::new(Alphabet::Hex, digits);
        keyboard.clone().with_text(text).unwrap_or(keyboard)
    };
    let typed = Screen::Bytes { keyboard: hex(14, "04A17C3D5E2F80"), number: crate::Number::Uid };
    give("", Nfc { draft: Some(Numbers::of(&tag)), ..of(&tag, typed) });
    give("", nothing(Screen::At(Place::Add(0))));

    let copy_ready = |there| Screen::CopyReady { there, is_looking: true };
    let there = |fits| Some(There { uid: Uid::new(&[0x04, 0xC2, 0x19, 0x7A, 0x33, 0x61, 0x3E]), fits });
    give("", of(&saved_tag, copy_ready(None)));
    let empty = InHand { kind: Kind::Ultralight { model: Model::NtagI2cPlus1k, is_large: false }, ..saved_tag.clone() };
    give("empty", of(&empty, copy_ready(None)));
    give("one", of(&saved_tag, copy_ready(there(true))));
    give("another", of(&saved_tag, copy_ready(there(false))));
    give("missing", of(&part, Screen::CopyReady { there: None, is_looking: false }));
    give("cut", of(&cut, Screen::CopyReady { there: None, is_looking: false }));
    let empty = Uid::new(&[0x04, 0xC2, 0x19, 0x7A, 0x33, 0x61, 0x3E]);
    give("", of(&with_link, Screen::At(Place::Prepare(empty, 0))));
    let to = There { uid, fits: true };
    let copying =
        |place| Screen::Copying { to, place, done: 40, total: 135, over: None, prepares: false, is_asked: false };
    for (words, place) in [("", Where::Here), ("away", Where::Away), ("another", Where::Another)] {
        give(words, of(&saved_tag, copying(place)));
    }
    give("long", of(&long, copying(Where::Away)));
    let nobody = There { uid: Uid::default(), fits: true };
    let place = Where::Here;
    let waits = Screen::Copying { to: nobody, place, done: 0, total: 0, over: None, prepares: false, is_asked: false };
    give("wait", of(&saved_tag, waits));
    for (words, copied) in [
        ("", Copied::Done),
        ("partly", Copied::Partly(3)),
        ("same", Copied::Same),
        ("password", Copied::Password),
        ("locked", Copied::Locked),
        ("not-taken", Copied::NotTaken),
        ("no-place", Copied::NoPlace),
        ("cut", Copied::Cut(Some(57))),
        ("cut-message", Copied::Cut(None)),
        ("another", Copied::Another),
        ("nobody", Copied::Nobody),
    ] {
        let (place, over) = (Where::Here, Some(copied));
        let over = Screen::Copying { to, place, done: 135, total: 135, over, prepares: false, is_asked: false };
        give(words, of(&saved_tag, over));
    }

    give("", nothing(Screen::At(Place::Unlocks(0))));
    give("", of(&part, Screen::At(Place::Open(0))));
    let filter = Kind::Ultralight { model: Model::Ntag213, is_large: false };
    give("filter", of(&InHand { kind: filter, ..part.clone() }, Screen::At(Place::Open(0))));
    let other = Kind::Ultralight { model: Model::Ultralight11, is_large: false };
    give("other", of(&InHand { kind: other, ..part.clone() }, Screen::At(Place::Open(0))));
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
    for (words, says_nothing) in [("", false), ("nothing", true)] {
        give(words, of(&part, Screen::Listening { says_nothing, seconds: 0 }));
    }
    for (words, is_here) in [("", true), ("wait", false)] {
        let with = Opening::Ready(secret, Risk::NoLimit);
        give(words, of(&part, Screen::Unlocking { with, is_here }));
    }
    let long_part = InHand { path: long.path.clone(), ..part.clone() };
    give("long", of(&long_part, Screen::Unlocking { with: Opening::Ready(secret, Risk::NoLimit), is_here: true }));
    for (words, unlocked) in [
        ("", Unlocked::All { read: 135, total: 135 }),
        ("part", Unlocked::Some { read: 133, total: 135 }),
        ("shown", Unlocked::Shown(Uid::new(&[0xE0, 0x04, 0x03, 0x50, 0x12, 0x34, 0x56, 0x78]))),
        ("already", Unlocked::Already),
        ("wrong", Unlocked::Wrong),
        ("none", Unlocked::NoPassword),
        ("another", Unlocked::Another),
        ("nobody", Unlocked::Nobody),
        ("risky", Unlocked::Risky),
    ] {
        give(words, of(&tag, Screen::Unlocked(unlocked)));
    }

    let speaks = [
        (Term::IsoA3, "04 A1 7C 3D 5E 2F 80"),
        (Term::IsoA4, "04 A1 7C 3D 5E 2F 80"),
        (Term::Desfire, "04 A1 7C 3D 5E 2F 80"),
    ];
    let speaks = lines(&speaks, None);
    give("", nothing(Screen::Speaks { lines: speaks, scroll: Scroll::default() }));
    give("", nothing(Screen::NoTag));
    if let Some(commands) = Commands::new("60 30A0 3000") {
        let exchange = Exchange { how: Some(How::FramesA), commands, within: 50, has_checksum: true };
        give("", nothing(Screen::Talking { exchange: exchange.clone(), over: None }));
        for (words, count, talked) in [
            ("", 3, Talked::All),
            ("nobody", 0, Talked::Nobody),
            ("other", 0, Talked::OtherKind),
            ("silence", 1, Talked::Silence),
            ("broken", 1, Talked::Damaged),
            ("long", 1, Talked::TooLong),
        ] {
            let mut answers = Answers::default();
            (0..count).for_each(|_| _ = answers.push(&[0; 4]));
            give(words, nothing(Screen::Talking { exchange: exchange.clone(), over: Some((uid, answers, talked)) }));
        }
    }
    let bytes = [0x04, 0xA1, 0x7C, 0x51];
    let written = Written { bytes, password: None, for_good: false, over: None };
    give("", nothing(Screen::Page { page: 41, write: None, over: None }));
    give("write", nothing(Screen::Page { page: 41, write: Some(written), over: None }));
    for (words, write, paged) in [
        ("", None, Paged::Over(Outcome::Read(bytes))),
        ("hidden", None, Paged::Over(Outcome::Hidden)),
        ("none", None, Paged::Over(Outcome::NoSuchPage)),
        ("unclear", None, Paged::Unclear),
        ("written", Some(written), Paged::Over(Outcome::Written(Some(bytes)))),
        ("same", Some(written), Paged::Over(Outcome::Same)),
        ("not-taken", Some(written), Paged::Over(Outcome::NotTaken([0; 4]))),
        ("password", Some(written), Paged::Over(Outcome::Password)),
        ("locked", Some(written), Paged::Over(Outcome::Locked)),
        ("for-good", Some(written), Paged::Over(Outcome::ForGood)),
        ("another", Some(written), Paged::Another),
        ("other", Some(written), Paged::OtherKind),
        ("nobody", Some(written), Paged::Nobody),
    ] {
        give(words, nothing(Screen::Page { page: 41, write, over: Some((uid, paged)) }));
    }

    let failed = |details| Screen::Failed { fault: Some(NearFault::WrongChip), details };
    give("", nothing(failed(None)));
    give("", nothing(failed(Some(Scroll::default()))));
    let file = |screen| Nfc::new(Hand::File(Line::of(FIGURE)), screen, style);
    give("", file(Screen::Opening));
    let error = |line, fault| Broken::Inside(Error { line, fault }.into());
    for (words, broken) in [
        ("", error(9, Fault::Missing("Pages total"))),
        ("version", error(2, Fault::OtherVersion(9))),
        ("gone", Broken::Outside(ProblemCode::NotFound)),
    ] {
        give(words, file(Screen::Broken { broken, details: None }));
    }
}
