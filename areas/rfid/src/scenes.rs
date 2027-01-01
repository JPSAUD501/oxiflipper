// SPDX-License-Identifier: GPL-3.0-only

//! Every screen, and each way that it goes wrong, for the pictures and for the tests. The two that send are here too,
//! because [`Shell::of_scene`](oxiflipper_ui::Shell::of_scene) draws them as if a key had opened them.

use oxiflipper_design::{Alphabet, Dial, Keyboard, Line, Scroll, Text};
use oxiflipper_protocol::oxi::{ProblemCode, TagCopyResultEnd};
use oxiflipper_rfid::{Card, Protocol};
use oxiflipper_tags::{Broken, Chip, Copied, Copying, Doors, Flaw, Hearing, Naming, Reader, Ready, There, Wrong};
use oxiflipper_ui::NewNames;

use crate::{
    Done, Draft, First, Half, Hand, Home, InHand, Kind, Place, Raw, Recording, Rfid, Stem, Unlocked, Ways, What, Work,
    Written,
    card::{with_number, wrong},
    screen::{Part, Purpose, Recordings, Screen, Then},
    waiting::Waiting,
};

const OFFICE: &str = "/ext/lfrfid/Trabalho.rfid";
const LONG: &str = "/ext/lfrfid/Garagem do prédio da rua de trás, vaga 13.rfid";

/// A card of this type with these numbers.
fn card(kind: Protocol, all: &[u64]) -> Option<Card> {
    all.iter().enumerate().try_fold(Kind(kind).blank()?, |card, (at, number)| with_number(&card, at, *number))
}

fn recording(name: &str, has: [bool; 2]) -> Recording {
    Recording { path: Line::from_format(format_args!("/ext/lfrfid/{name}")), has }
}

/// None of the cards is one that its type cannot have, or the last scenes are missing.
pub(crate) fn all(give: &mut dyn FnMut(&'static str, Rfid)) -> Option<()> {
    let fob = card(Protocol::Em4100, &[1, 23456])?;
    let office = InHand { path: Some(Line::of(OFFICE)), ..InHand::new(card(Protocol::H10301, &[12, 34567])?) };
    let country = Text::of("Brazil");
    let pet = InHand { country, ..InHand::new(card(Protocol::FdxB, &[76, 123_456_789_012])?) };
    let nothing = |screen| Rfid::new(Hand::Nothing, screen);
    let read = |screen| Rfid::new(Hand::Card(InHand::new(fob)), screen);
    let saved = |screen| Rfid::new(Hand::Card(office.clone()), screen);
    let of = |card: InHand, screen| Rfid::new(Hand::Card(card), screen);
    let details = || Screen::Details { scroll: Scroll::default(), is_asking: false };

    give("", nothing(Screen::At(Place::Home(Home::Read))));
    // A card that was read and not saved waits as the first row.
    let waiting = Waiting::kept(Draft { card: fob, password: None });
    give("waits", Rfid { waiting, ..nothing(Screen::At(Place::Home(Home::Waiting))) });
    for (words, hearing) in [("", Hearing::Nothing), ("something", Hearing::Something), ("begins", Hearing::Begins)] {
        give(words, nothing(Screen::Read { hearing }));
    }
    give("", nothing(Screen::Ways { selected: 0 }));
    give("chosen", Rfid { listen: crate::reading::WAYS[1].1, ..nothing(Screen::Ways { selected: 2 }) });
    give("", read(Screen::At(Place::Found(0))));
    give("use", saved(Screen::At(Place::Found(1))));
    give("animal", of(pet.clone(), Screen::At(Place::Found(2))));
    give("", read(Screen::At(Place::More(0))));
    let naming =
        |row| Screen::Naming { naming: Naming::on_row(row, "EM4100 25-12-2026 14.32"), is_known: true, saving: None };
    give("", read(naming(0)));
    give("type", read(naming(4)));
    give("", read(naming(6)));
    let name = Line::of("Escritório");
    give("", read(Screen::Saved { name: name.clone(), problem: None }));
    give("failed", read(Screen::Saved { name: name.clone(), problem: Some(ProblemCode::Failed) }));
    give("in-use", read(Screen::Saved { name, problem: Some(ProblemCode::Exists) }));

    give("", saved(Screen::At(Place::Ready)));
    let long = InHand { path: Some(Line::of(LONG)), ..office.clone() };
    give("long", of(long.clone(), Screen::At(Place::Ready)));
    give("", saved(details()));
    give("read", read(details()));
    give("animal", of(pet.clone(), details()));
    let locked = InHand { password: Some(0x5124_3648), ..office.clone() };
    give("password", of(locked, Screen::Details { scroll: Scroll::down(6), is_asking: false }));
    give("", saved(Screen::At(Place::Edit(0))));
    give("favorite", of(long, Screen::At(Place::Edit(4))));

    give("", saved(Screen::Locks { selected: 0, offered: None }));
    give("offered", saved(Screen::Locks { selected: 0, offered: Some(0x3C5A_91E7) }));
    let password = |text: &str| {
        let keyboard = Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]);
        keyboard.clone().with_text(text).unwrap_or(keyboard)
    };
    let ask = |keyboard| Screen::Password { keyboard, purpose: Purpose::Lock, is_warned: false };
    give("", saved(ask(password(""))));
    let mut known = password("");
    known.offer("51243648");
    give("known", saved(ask(known)));

    let ready = |there, locks| Screen::CopyReady { ready: Ready { there, locks }, heard: None, is_looking: false };
    for (words, there, locks) in [
        ("", There::Silent, false),
        ("one", There::One(Text::of("EM4100")), false),
        ("same", There::Same, false),
        ("same-lock", There::Same, true),
        ("another", There::Another, false),
    ] {
        give(words, saved(ready(there, locks)));
    }
    let copying = |copying| Screen::Copying { copying, there: None };
    give("", saved(copying(Copying::Going)));
    for (words, copied) in [
        ("", Copied::Done { chip: Chip::T5577, password: None }),
        ("em4305", Copied::Done { chip: Chip::Em4305, password: None }),
        ("locked", Copied::Done { chip: Chip::T5577, password: Some(0x5124_3648) }),
        ("write-down", Copied::WriteDown { chip: Chip::T5577, password: 0x5124_3648 }),
        ("has-password", Copied::Locked),
        ("no-change", Copied::NoChange),
        ("none", Copied::NoneThere),
        ("never", Copied::Never),
    ] {
        give(words, saved(copying(Copying::Over(copied))));
    }

    let numbers = |selected| Screen::Numbers { selected, is_saving: false };
    give("", Rfid { draft: Some(office.card), ..saved(numbers(0)) });
    give("new", Rfid { draft: Some(fob), ..nothing(numbers(3)) });
    // Its bytes say one thing and its sum another.
    let wrong = Card::new(Protocol::Nexwatch, &[0x20, 0, 0, 0, 9, 0x10, 0, 0]).filter(|card| wrong(card).is_some())?;
    give("wrong", Rfid { draft: Some(wrong), ..nothing(numbers(3)) });
    let dial = |text| Screen::Dial { dial: Dial::new(text), at: 0 };
    give("", Rfid { draft: Some(office.card), ..saved(dial("012")) });
    give("too-much", Rfid { draft: Some(office.card), ..saved(dial("912")) });
    let animal = Screen::Dial { dial: Dial::new("123456789012"), at: 1 };
    give("animal", Rfid { draft: Some(pet.card), ..nothing(animal) });
    let viking = Card::new(Protocol::Viking, &[0x1A, 0x2B, 0x3C, 0x4D])?;
    give("hex", Rfid { draft: Some(viking), ..nothing(numbers(0)) });
    // Its number is in base 16 wherever a person sees it, so it is typed that way too.
    give("hex", Rfid { draft: Some(viking), ..nothing(crate::typed_in_hex("1A2B3C4D", Some(0))) });
    let awid = card(Protocol::Awid, &[])?;
    give("", Rfid { draft: Some(awid), ..nothing(crate::bytes_of(&awid)) });

    for doors in [Doors::Tools, Doors::New, Doors::Unlock] {
        give("", nothing(Screen::At(Place::Doors(doors, 0))));
    }
    give("", nothing(Screen::At(Place::Types(0))));
    give("", nothing(Screen::UnlockReady { heard: None, is_looking: false }));
    give("one", nothing(Screen::UnlockReady { heard: Some(office.card), is_looking: false }));
    give("", nothing(Screen::Unlocking { there: None, last: None, done: 12, total: 128 }));
    for (words, unlocked) in [
        ("", Unlocked::Opened { password: 0x5124_3648, is_empty: false }),
        ("empty", Unlocked::Opened { password: 0x5124_3648, is_empty: true }),
        ("already", Unlocked::Already),
        ("none", Unlocked::NoneThere),
        ("another", Unlocked::Another),
        ("not-opened", Unlocked::NoneOpened),
    ] {
        give(words, nothing(Screen::Unlocked(unlocked)));
    }

    let mut recordings = Recordings::on_row(1);
    recordings.window.put(0, recording("Gravação 1", [true, true]));
    recordings.window.put(1, recording("Portão novo", [true, false]));
    recordings.window.ends(2);
    give("", nothing(Screen::Recordings(recordings)));
    let mut none = Recordings::on_row(0);
    none.window.ends(0);
    give("empty", nothing(Screen::Recordings(none)));
    let one = |has, screen| Rfid::new(Hand::Recording(recording("Gravação 1", has)), screen);
    let both = [true, true];
    give("", nothing(Screen::At(Place::RecordReady)));
    give("", nothing(Screen::Record { names: NewNames::START, percent: 30 }));
    give("second", nothing(Screen::Record { names: NewNames::START, percent: 70 }));
    give("", one(both, Screen::Recorded { problem: None }));
    for (words, code) in [("slow", ProblemCode::TooLong), ("failed", ProblemCode::Failed)] {
        give(words, nothing(Screen::Recorded { problem: Some(code) }));
    }
    give("", one(both, Screen::At(Place::Recording(0))));
    give("half", one([false, true], Screen::At(Place::Recording(1))));
    give("", one(both, Screen::Analyzing));
    give("", one(both, Screen::NoCard));

    // The two that send a reader: a card in hand, and a recording that is played.
    for (words, reader) in [("", Reader::Unknown), ("reader", Reader::Near)] {
        give(words, read(Screen::Use { what: What::Card(fob), reader, ends_after: 0 }));
    }
    for (words, skips) in [("", false), ("skips", true)] {
        give(words, one(both, Screen::Sending { half: Half::First, skips }));
    }

    // What a paired program does on a screen of its own: it is acting, and when it is over the result is read.
    let raw = recording("Gravação 1", both).file(Half::First);
    for (words, work) in [
        ("using", Work::Use { what: What::Card(fob), seconds: 0 }),
        ("sending", Work::Send { path: raw, seconds: 0 }),
        ("copying", Work::Copy { card: fob, there: None, old: None, new: None, path: None, from: None }),
        ("unlocking", Work::Unlock { there: None, first: First::of([]), and_known: true }),
        ("recording", Work::Record { stem: Stem::New(NewNames::START), seconds: 0, ways: Ways::Both }),
        ("looking", Work::Analyze { recording: recording("Gravação 1", both) }),
        ("saving", Work::Edit { path: Line::of(OFFICE), revision: 0, number: Raw::default(), as_typed: false }),
    ] {
        give(words, nothing(Screen::Running { work, done: false }));
    }
    give("done", nothing(Screen::Running { work: Work::Suggest, done: true }));
    let done = Done::Written(Written { end: TagCopyResultEnd::NoChange, ..Written::default() });
    give("failed", Rfid { done, ..nothing(Screen::Running { work: Work::Suggest, done: true }) });
    give("", nothing(Screen::Kinds { from: 0, is_over: false }));

    let file = |screen| Rfid::new(Hand::File(Line::of(OFFICE)), screen);
    give("", file(Screen::Opening { then: Then::Open }));
    give("", file(Screen::Opening { then: Then::Copy }));
    let error = |line, flaw| Broken::Inside(Wrong { line, flaw });
    for (words, broken) in [
        ("", error(3, Flaw::Missing(Text::of("Data")))),
        ("type", error(3, Flaw::Unknown)),
        ("version", error(2, Flaw::OtherVersion(9))),
        ("other", error(1, Flaw::OtherKind)),
        ("damaged", Broken::Outside(ProblemCode::Damaged)),
        ("gone", Broken::Outside(ProblemCode::NotFound)),
        ("not-yet", Broken::Elsewhere(ProblemCode::Unsupported)),
    ] {
        give(words, file(Screen::Broken { broken, details: None, part: Part::Reading }));
    }
    let broken = error(3, Flaw::Missing(Text::of("Data")));
    give("", file(Screen::Broken { broken, details: Some(Scroll::default()), part: Part::Reading }));
    Some(())
}
