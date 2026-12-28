// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up signals in it. The ones that send are not here, because only a key or a program begins them.

use core::num::NonZeroU32;

use oxiflipper_design::{Alphabet, Dial, Keyboard, Line, Text};
use oxiflipper_gps::Time;
use oxiflipper_ports::codes::{Code, Extra, Fact, Maker, Name, Owner, Pace, Protocol, Remote, Strength};
use oxiflipper_ports::ears::pages::{Call, Function, Speed};
use oxiflipper_ports::ears::weather::{Reading, Sensor, Tire, TireSensor};
use oxiflipper_ports::{Band, Barred, Region};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::Choice;

use crate::{
    About, Asked, Brand, Chosen, Counter, Fault, Folder, For, Gist, Goes, Gps, Heard, HearsFrom, Kind, List, ListEdit,
    Lists, Log, Meaning, Model, Modulation, Module, Numbers, Of, Opened, Options, Page, Part, Place, Problem, Report,
    Screen, Sent, Sheet, Sky, Strongest, Subghz, Waiting, What, Where, Why, Wrong,
    lessons::{Course, Does, Whose},
    make::{Making, whole},
    name::{Naming, Offered},
    teach::{later, stages},
    words,
};

const WHEN: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 30, second: 4 };
const PATH: &str = "/ext/subghz/Casa/Portão da rua.sub";
const THERE: Where = Where { latitude: -23_550_520, longitude: -46_633_310 };
const HERE: Where = Where { latitude: -23_559_810, longitude: -46_626_140 };
const SEEN: Sky = Sky::Speaks {
    place: Some(HERE),
    satellites: Some(9),
    time: Some(Time { hour: 17, minute: 30, second: 4 }),
    speed: 9_600,
};
const NO_PLACE: Sky = Sky::Speaks { place: None, satellites: Some(2), time: None, speed: 9_600 };

fn blank(screen: Screen) -> Subghz {
    Subghz { log: Log::Kept, ..Subghz::new(Place::new(screen), &Options::default()) }
}

/// One screen over another.
fn over(below: Screen, screen: Screen) -> Subghz {
    let mut area = blank(below);
    area.way.push(Place::new(screen));
    area
}

fn on_row(mut area: Subghz, row: u8) -> Subghz {
    area.way.top_mut().row = row;
    area
}

fn heard(at: u8, protocol: Option<Protocol>, tail: u16, strength: i16) -> Heard {
    let gist = protocol.map_or(Gist::Unknown { tail }, |protocol| Gist::Remote { protocol, tail });
    Heard { at, gist, maker: None, strength: Strength(strength), times: 1, is_saved: false, is_again: false }
}

/// A weather sensor, one that says nothing but the temperature, a tire and a page.
fn sensed(mut area: Subghz) -> Subghz {
    let page = "Fogo no galpao 3, Rua das Flores 120";
    for (at, report) in [weather(), cold(), tire(), paged(page)].into_iter().enumerate() {
        let maker = if let Report::Page(_) = report { Name::new(page[..Name::LONGEST].trim_end()) } else { None };
        let heard = Heard { gist: report.gist(), maker, ..heard(at as u8, None, 0, -520 - 90 * at as i16) };
        area.rows.hear(&heard, Of::Air);
    }
    area
}

fn weather() -> Report {
    Report::Weather(Reading::again(Sensor::NexusTh, 36, 0x781B_1F39, 0))
}

/// Below zero, with a weak battery.
fn cold() -> Report {
    Report::Weather(Reading::again(Sensor::ThermoProTx4, 37, 0x12_1D3D_A464, 0))
}

/// From a file, with a sum that does not fit it.
fn wrong() -> Report {
    Report::Weather(Reading::again(Sensor::Oregon2, 32, 0x1D20_4850, 24 << 56 | 0x4400_5245))
}

fn tire() -> Report {
    Report::Tire(Tire { sensor: TireSensor::SchraderGg4, data: 0x4F01_2345_6758_4B00 })
}

fn paged(text: &str) -> Report {
    let call = Call { speed: Speed::Baud1200, address: 1_234_567, function: Function::D, is_cut: false };
    Report::Page(Page { call, text: Line::of(text), is_damaged: false })
}

/// With four remotes in its list, and the first one chosen.
fn listened(mut area: Subghz) -> Subghz {
    for (at, protocol, tail, strength) in [
        (0, Some(Protocol::Princeton), 0x3F01, -480),
        (1, Some(Protocol::Came), 0x0B52, -700),
        (2, Some(Protocol::SecurityPlus2), 0x91C4, -810),
        (3, None, 0xAA5F, -870),
    ] {
        area.rows.hear(&heard(at, protocol, tail, strength), Of::Air);
    }
    area.rows.save(1, "Garagem");
    let again = Heard { times: 3, is_again: true, ..heard(0, Some(Protocol::Princeton), 0x3F01, -480) };
    area.rows.hear(&again, Of::Air);
    area
}

fn known(mut area: Subghz, about: About, kind: Option<Kind>) -> Subghz {
    if about == About::File {
        area.path = Line::of(PATH);
    }
    let modulation = Some(Modulation::Am650);
    area.opened = kind.map(|kind| Opened { frequency: 433_920_000, modulation, place: None, kind, when: WHEN });
    area.opened_of = Some((about, 0));
    area
}

/// What is open was heard at a known place.
fn placed(mut area: Subghz) -> Subghz {
    if let Some(opened) = &mut area.opened {
        opened.place = Some(THERE);
    }
    area
}

fn under(mut area: Subghz, sky: Sky) -> Subghz {
    area.radio.gps = Gps::Automatic;
    area.sky = Some(sky);
    area
}

/// What the protocol of a code says about it.
fn means(serial: u64, button: u8, counter: Option<u32>, arrows: [Option<u8>; 4], more: &[Fact]) -> Meaning {
    let mut facts = [None; Fact::MOST];
    let first = [Some(Fact::serial(serial)), Some(Fact::Button(button, None)), counter.map(Fact::Counter)];
    let all = first.into_iter().flatten().chain(more.iter().copied());
    facts.iter_mut().zip(all).for_each(|(place, fact)| *place = Some(fact));
    Meaning { remote: Some(Remote { serial, button, counter }), arrows, facts }
}

fn simple() -> Option<Kind> {
    let pace = Pace { pulse: 400, guard: Some(30) };
    let code = Code::new(Protocol::Princeton, 24, 0x5C_3F01)?.with(Extra::Pace(pace));
    let means = means(0x5_C3F0, 1, None, [2, 4, 8, 0xF].map(Some), &[Fact::Pulse(400), Fact::Guard(30)]);
    Some(Kind::Code { code, means, mode: 0 })
}

/// One whose counter moves, and that has more than one button.
fn rolling() -> Option<Kind> {
    let maker = Maker { name: Some(*Owner::HCS101.name()), seed: None };
    let code = Code::new(Protocol::KeeLoq, 64, 0x0004_CF80_80FC_5804)?.with(Extra::Maker(maker));
    let more = [Fact::Fixed(0x201A_3F01), Fact::Hopping(0x01F3_2000), Fact::Maker];
    Some(Kind::Code { code, means: means(0x1A_3F01, 2, Some(0x01F3), [1, 4, 8, 0xA].map(Some), &more), mode: 0 })
}

/// One whose buttons have words.
fn alarm() -> Option<Kind> {
    let code = Code::new(Protocol::GangQi, 34, 0x2A7_7904)?;
    Some(Kind::Code { code, means: means(0x2A7, 0xE, None, [Some(0xD), Some(0xB), Some(0x7), None], &[]), mode: 0 })
}

const RECORDING: Option<Kind> = Some(Kind::Recording { milliseconds: 3_200, pulses: 1_284 });

fn recording(mut area: Subghz) -> Subghz {
    for at in 0..90_u32 {
        let loud = if at % 14 < 6 { -520 } else { -930 };
        area.samples.add(Strength(loud - (at % 7) as i16 * 9), 1 + at);
    }
    area
}

fn with(mut area: Subghz, sheet: Sheet) -> Subghz {
    area.sheet = sheet;
    area
}

fn offered() -> Offered {
    Offered { taken: 0, made: Text::of("Princeton 25-12-2026 14.30") }
}

fn typing(area: Subghz, keyboard: Keyboard) -> Subghz {
    with(area, Sheet::Naming(Naming { keyboard: Some(keyboard), ..Naming::default() }))
}

/// The kind of this maker in this row of its list.
fn model(maker: &str, row: usize) -> Option<Model> {
    let brand = <Brand as Choice>::ALL.iter().find(|brand| brand.name() == maker)?;
    brand.models().nth(row)
}

fn making(screen: Screen, model: Model, first: u64) -> Subghz {
    let numbers = Some(Numbers { first, button: 6, counter: 2, seed: 0x5E11_3F01 });
    let naming = Naming { offered: Some(offered()), name: Text::of("Garagem"), ..Naming::default() };
    let names = Screen::Names(About::New);
    let area = if screen == names { blank(names) } else { over(names, screen) };
    with(area, Sheet::Making(Making { model, title: whole(model), numbers, is_typed: false, naming }))
}

fn dial(mut area: Subghz, text: &str) -> Subghz {
    area.sheet.set_dial(Dial::new(text));
    area
}

fn trouble(why: Option<Why>, screen: Screen) -> Subghz {
    let mut area = known(over(Screen::Gate, screen), About::File, simple());
    area.why = why;
    area
}

fn problem(problem: Problem) -> Subghz {
    let mut area = known(over(Screen::Gate, Screen::Problem), About::File, simple());
    area.problem = problem;
    area
}

fn did_not_open(wrong: Option<Wrong>, code: ProblemCode) -> Subghz {
    let mut area = known(blank(Screen::Gate), About::File, None);
    area.why = wrong.map(|wrong| Why::Fault(Fault { line: 4, field: Text::of("Frequency"), wrong }));
    area.did_not_open(&What::File(Line::of(PATH)), code);
    area
}

fn listed(mut area: Subghz) -> Subghz {
    let mut lists = Lists::NONE;
    for frequency in [433_075_000, 434_175_000, 868_300_000] {
        lists.add(List::Mine, frequency);
    }
    for frequency in [315_000_000, 433_920_000, 433_920_000, 868_350_000] {
        lists.add(List::Hopping, frequency);
    }
    area.sheet.set_lists(lists);
    area
}

fn in_region(area: Subghz) -> Subghz {
    let band = |from, to, duty| Some(Band { from, to, power: 12, duty });
    let bands = [band(433_050_000, 434_790_000, 50), band(868_150_000, 868_550_000, 10), None, None, None, None];
    with(area, Sheet::Region { region: Some(Region { country: *b"BR", bands }), waits: [0; Region::BANDS] })
}

fn folder(area: Subghz, names: &[(&str, bool)]) -> Subghz {
    let mut folder = Folder::default();
    names.iter().for_each(|(name, is_folder)| folder.push(name, *is_folder));
    folder.is_read = true;
    with(area, Sheet::Folder(folder))
}

/// A search that heard this much, found others before, and has this one now.
fn searched(is_on: bool, others: &[u32], now: Option<u32>) -> Subghz {
    let mut area = blank(Screen::Analyzer { is_on });
    let strongest = |hertz| Strongest { hertz, strength: Strength(-520) };
    for hertz in others {
        area.finder.now = Some(strongest(*hertz));
        area.finder.rest();
    }
    area.finder.now = now.map(strongest);
    if !is_on {
        area.finder.rest();
    }
    for at in 0..60_u32 {
        let loud = if now.is_some() && at > 40 { -520 } else { -980 };
        area.samples.add(Strength(loud - (at % 5) as i16 * 11), 0);
    }
    area
}

fn repeated(mut area: Subghz) -> Subghz {
    for (at, protocol, times) in [(4, Protocol::Princeton, 3), (5, Protocol::Came, 1)] {
        area.rows.hear(&Heard { times, ..heard(at, Some(protocol), 0x3F01 + u16::from(at), -500) }, Of::Repeated);
    }
    area.sent = 36;
    area
}

/// A remote that did not exist before.
fn each_new(give: &mut dyn FnMut(&'static str, Subghz)) {
    give("", blank(Screen::Makers));
    let (Some(atomo), Some(slh), Some(nice), Some(bett), Some(allmatic)) =
        (model("CAME", 4), model("FAAC", 0), model("Nice", 0), model("BETT", 0), model("Allmatic", 0))
    else {
        return;
    };
    give("", on_row(blank(Screen::Kinds(atomo.brand())), 4));
    give("not-sure", on_row(blank(Screen::Kinds(allmatic.brand())), 2));
    give("same-band", blank(Screen::Kinds(nice.brand())));
    let mut opening = making(Screen::Names(About::New), slh, 0);
    if let Sheet::Making(making) = &mut opening.sheet {
        making.numbers = None;
    }
    give("", opening);
    give("", making(Screen::NoKeys, slh, 0));
    give("new", on_row(making(Screen::Names(About::New), atomo, 0x1A2B_3F01), 5));
    give("", making(Screen::Numbers, slh, 0x0A5_C3F1));
    give("two", making(Screen::Numbers, atomo, 0x1A2B_3F01));
    give("code", making(Screen::Numbers, bett, 0x3F10));
    let hex = Keyboard::new(Alphabet::Hex, 5).with_lengths(&[5]).with_text("7FFFF");
    if let Some(mut keyboard) = hex {
        let typed = |keyboard| {
            let mut area = making(Screen::TypeNumber(Part::Code), bett, 0x3F10);
            if let Sheet::Making(making) = &mut area.sheet {
                making.naming.keyboard = Some(keyboard);
            }
            area
        };
        give("", typed(keyboard.clone()));
        keyboard.offer("7FFFF");
        give("not-valid", typed(keyboard));
    }
    give("", known(blank(Screen::Made(atomo)), About::File, None));
    let mut no_keys = making(Screen::Problem, slh, 0x0A5_C3F1);
    no_keys.problem = Problem::no_key().again(Screen::Saving(About::New));
    give("new-no-keys", no_keys);
}

const OLD: &str = "/ext/subghz/Casa/Controle antigo.sub";
/// More steps than all lessons have.
const STEPS: usize = 80;

/// How a receiver learns a remote.
fn each_lesson(give: &mut dyn FnMut(&'static str, Subghz)) {
    let of = |screen| known(blank(screen), About::File, rolling());
    let doorhan = Course::of(Protocol::KeeLoq, "DoorHan");
    give("", of(Screen::Teaches(doorhan)));
    give("remote", of(Screen::Teaches(Course::of(Protocol::KeeLoq, "BFT"))));
    give("board", of(Screen::Teaches(Course::of(Protocol::KeeLoq, "AN-Motors"))));

    // The same step is in more than one lesson.
    let mut names = [""; STEPS];
    for lesson in Course::all().flat_map(Course::lessons) {
        if lesson.risks_the_old() {
            give("", of(Screen::TeachWarning(lesson)));
        }
        for stage in stages(lesson, NonZeroU32::MIN) {
            let task = stage.task();
            let mut places = names.iter_mut().take_while(|name| **name != task.name);
            let Some(place) = places.find(|name| name.is_empty()) else { continue };
            *place = task.name;
            let area = of(Screen::Teach(stage));
            match task.does {
                Does::Chooses => {
                    let copies = |names: &[&str]| {
                        let mut folder = Folder::default();
                        names.iter().for_each(|name| folder.push(name, false));
                        folder.is_read = true;
                        with(of(Screen::Teach(stage)), Sheet::Copies(folder))
                    };
                    give("opening", area);
                    give("", copies(&["Controle antigo.sub", "Casa da praia/Portão da garagem.sub"]));
                    give("empty", copies(&[]));
                }
                Does::Sends(Whose::Old, _) => give(task.name, with(area, Sheet::Old(Line::of(OLD)))),
                _ => give(task.name, area),
            }
        }
    }

    let Some(slh) = Course::of(Protocol::FaacSlh, "").lessons().nth(1) else { return };
    for stage in stages(slh, NonZeroU32::MIN) {
        let after = |sent, is_quiet| {
            let mut area = of(Screen::Teach(stage));
            (area.way.top_mut().sent, area.is_quiet) = (sent, is_quiet);
            area
        };
        if stage.task().name == "master-hear" {
            give("heard", after(Sent::Done, false));
            give("quiet", after(Sent::Nothing, true));
        }
    }
    each_moment(give);
}

/// What a step looks like while its time goes by, and how it ends.
fn each_moment(give: &mut dyn FnMut(&'static str, Subghz)) {
    let of = |protocol, maker, way, task: &str| {
        let lesson = Course::of(protocol, maker).lesson(way)?;
        stages(lesson, NonZeroU32::MIN).find(|stage| stage.task().name == task)
    };
    let at = |stage, sent, pressed, is_short, has_paused, passed| {
        let mut area = known(blank(Screen::Teach(stage)), About::File, rolling());
        area.way.top_mut().sent = sent;
        later(&mut area, pressed, is_short, has_paused, passed);
        with(area, Sheet::Old(Line::of(OLD)))
    };
    let (now, done) = (Sent::Now(oxiflipper_ports::codes::Key::Ok), Sent::Done);
    if let Some(wait) = of(Protocol::KeeLoq, "DoorHan", "radio", "wait-ten") {
        give("counts", at(wait, Sent::Nothing, 0, false, true, 3_400));
        give("waited", at(wait, done, 0, false, true, 10_000));
    }
    if let Some(attempt) = of(Protocol::KeeLoq, "DoorHan", "remote", "try") {
        give("before-try", at(attempt, Sent::Nothing, 0, false, false, 1_200));
        give("tried", at(attempt, done, 1, false, true, 0));
        for screen in [Screen::Worked(attempt), Screen::Taught, Screen::DidNotWork(attempt)] {
            give("", known(blank(screen), About::File, rolling()));
        }
    }
    if let Some(learn) = of(Protocol::KeeLoq, "BFT", "box", "send-learn") {
        give("holding", at(learn, now, 0, false, true, 2_600));
        give("let-go", at(learn, now, 0, false, true, 4_100));
        give("too-short", at(learn, done, 0, true, true, 0));
    }
    if let Some(copy) = of(Protocol::KeeLoq, "DoorHan", "copy", "copy-left") {
        give("two-more", at(copy, done, 1, false, true, 0));
        give("once-more", at(copy, done, 2, false, true, 0));
    }
    if let Some(off) = of(Protocol::KeeLoq, "AN-Motors", "learn", "send-off") {
        give("sending", at(off, now, 0, false, true, 600));
        give("sent", at(off, done, 1, false, true, 0));
    }
}

pub(crate) fn each(give: &mut dyn FnMut(&'static str, Subghz)) {
    let file = |screen| known(blank(screen), About::File, simple());
    let rolls = |screen| known(blank(screen), About::File, rolling());
    let listening = Screen::Listen { is_on: true };
    let stopped = Screen::Listen { is_on: false };

    let left = |heard, has_recording| Subghz {
        waiting: Waiting { heard, has_recording, is_read: true },
        ..blank(Screen::Signals)
    };
    give("", left(0, false));
    give("left", on_row(left(3, true), 7));
    give("", blank(listening));
    give("quiet", Subghz { is_quiet: true, ..blank(listening) });
    give("outside", Subghz { hears_from: HearsFrom::Outside, ..blank(listening) });
    give("inside-again", Subghz { hears_from: HearsFrom::InsideAgain, ..blank(listening) });
    give("sensors", sensed(blank(listening)));
    give("sensors-stopped", on_row(sensed(blank(stopped)), 3));
    give("no-place", under(blank(listening), NO_PLACE));
    give("satellites", under(blank(listening), SEEN));
    give("some", listened(blank(listening)));
    let mut loud = on_row(listened(Subghz { bars: 3, ..blank(listening) }), 2);
    loud.radio.listening.setting.modulation = Chosen::Ours(Modulation::Fm238);
    give("loud", loud);
    give("lock", on_row(listened(blank(listening)), 4));
    give("stopped", on_row(listened(blank(stopped)), 4));
    let mut full = listened(blank(stopped));
    full.rows.fill(true);
    give("full", full);
    give("opening", Subghz { log: Log::Unread, ..blank(listening) });
    give("from-card", listened(Subghz { has_older: true, ..blank(stopped) }));
    let not_kept = |screen| Subghz { log: Log::NotKept, ..blank(screen) };
    give("no-card", not_kept(listening));
    give("not-kept", listened(not_kept(stopped)));
    give("oldest-goes", listened(Subghz { goes_next: Some(Goes::Oldest), ..blank(listening) }));
    give("unknown-goes", listened(Subghz { goes_next: Some(Goes::Unknown), ..blank(listening) }));
    give("", listened(over(stopped, Screen::NewList)));

    let found = || known(listened(over(listening, Screen::Found)), About::Heard, simple());
    give("", found());
    give("send", on_row(found(), 1));
    let mut unknown = known(listened(over(listening, Screen::Found)), About::Heard, None);
    (unknown.heard, unknown.opened_of) = (3, Some((About::Heard, 3)));
    give("unknown", unknown);
    let sensor = |at, report| {
        let mut area = known(sensed(over(listening, Screen::Found)), About::Heard, Some(Kind::Report(report)));
        (area.heard, area.opened_of) = (at, Some((About::Heard, at)));
        area
    };
    give("weather", sensor(0, weather()));
    give("cold", sensor(1, cold()));
    give("tire", sensor(2, tire()));
    give("page", sensor(3, paged("Fogo no galpao 3, Rua das Flores 120")));
    give("", known(listened(over(listening, Screen::Removed)), About::Heard, simple()));

    let naming = |screen| {
        let area = known(listened(over(listening, screen)), About::Heard, simple());
        with(area, Sheet::Naming(Naming { offered: Some(offered()), name: Text::of("Garagem"), ..Naming::default() }))
    };
    let letters = || Keyboard::new(Alphabet::File, 64);
    give("", naming(Screen::Names(About::Heard)));
    give("type", on_row(naming(Screen::Names(About::Heard)), 4));
    let made = letters().with_suggestion(offered().made.as_str());
    give("", typing(naming(Screen::TypeName(About::Heard)), made));
    let mut taken = letters();
    taken.offer("Garagem 2");
    give("taken", typing(naming(Screen::TypeName(About::Heard)), taken));
    give("", naming(Screen::Saving(About::Heard)));
    give("", naming(Screen::Saved));

    each_new(give);
    each_lesson(give);

    give("", known(blank(Screen::Gate), About::File, None));
    give("", file(Screen::Gate));
    let done = |mut area: Subghz| {
        area.way.top_mut().sent = Sent::Done;
        area
    };
    give("after", done(file(Screen::Gate)));
    give("counts", rolls(Screen::Gate));
    let mut outside = file(Screen::Gate);
    outside.radio.module = Module::Outside;
    give("outside", outside);
    let tape = |screen| known(blank(screen), About::File, RECORDING);
    give("", tape(Screen::Gate));
    give("after", done(tape(Screen::Gate)));
    give("", rolls(Screen::Buttons));
    give("alarm", known(blank(Screen::Buttons), About::File, alarm()));
    give("", file(Screen::Done(Asked::Send { times: Some(NonZeroU32::MIN) })));

    let asked = |asked| file(Screen::Asked(asked));
    give("listen", asked(Asked::Listen));
    let mut half = asked(Asked::Record { seconds: 10 });
    half.samples.percent = 40;
    give("record", half);
    give("open", asked(Asked::Facts));
    give("save", asked(Asked::Save));
    give("find", blank(Screen::Asked(Asked::Find)));
    give("status", blank(Screen::Asked(Asked::Status)));
    let brand = Some(Brand::FIRST);
    give("kinds", blank(Screen::Asked(Asked::Kinds(brand))));
    let plain = Sheet::Plain { from: Line::of("/ext/keys.txt"), start: None, free: None };
    give("encrypt", with(asked(Asked::Encrypt { is_numbered: false }), plain));
    give("listen", file(Screen::Done(Asked::Listen)));
    give("record", file(Screen::Done(Asked::Record { seconds: 10 })));
    give("open", file(Screen::Done(Asked::Facts)));
    give("save", file(Screen::Done(Asked::Save)));
    give("kinds", blank(Screen::Done(Asked::Kinds(brand))));
    let mut answered = blank(Screen::Done(Asked::Find));
    answered.finder.now = Some(Strongest { hertz: 433_657_000, strength: Strength(-520) });
    answered.finder.rest();
    give("find", answered);
    give("find-nothing", blank(Screen::Done(Asked::Find)));

    give("", file(Screen::Details(About::File)));
    give("rolling", rolls(Screen::Details(About::File)));
    give("recording", tape(Screen::Details(About::File)));
    give("place", placed(file(Screen::Details(About::File))));
    let report = |report| known(blank(Screen::Details(About::File)), About::File, Some(Kind::Report(report)));
    give("weather", report(weather()));
    give("wrong-sum", report(wrong()));
    give("tire", report(tire()));
    give("page", report(paged("Fogo no galpao 3, Rua das Flores 120, fundos. Levar a chave do hidrante")));
    give("page-empty", report(paged("")));
    give("heard", known(listened(over(listening, Screen::Details(About::Heard))), About::Heard, simple()));
    give("", rolls(Screen::Edit(About::File)));
    give("recording", tape(Screen::Edit(About::File)));
    give("place", placed(file(Screen::Edit(About::File))));
    give("heard", known(listened(over(listening, Screen::Edit(About::Heard))), About::Heard, simple()));
    give("", rolls(Screen::Counter));
    give("", rolls(Screen::Moves));
    for (words, mode) in [("", 0), ("in-turn", 1), ("leaps", 2), ("stays", 6)] {
        give(words, rolls(Screen::Move(mode)));
    }
    if let Some(hex) = Keyboard::new(Alphabet::Hex, 4).with_lengths(&[4]).with_text("01F3") {
        give("", with(rolls(Screen::TypeCounter), Sheet::Counter(hex)));
    }
    give("", rolls(Screen::FarAhead));
    give("", rolls(Screen::Changing(Counter::Is(0x01F4))));

    let position = || file(Screen::Position(About::File));
    give("", under(placed(position()), SEEN));
    give("off", placed(position()));
    give("no-answer", under(placed(position()), Sky::NoAnswer));
    give("no-place", under(placed(position()), NO_PLACE));
    give("only-here", under(position(), SEEN));
    give("", under(placed(file(Screen::Places(About::File))), SEEN));

    give("begin", blank(Screen::Record));
    give("outside", Subghz { hears_from: HearsFrom::Outside, ..blank(Screen::Record) });
    give("", recording(blank(Screen::Record)));
    let mut lost = recording(blank(Screen::Record));
    lost.samples.is_cut = true;
    give("lost", lost);
    let recognized = |screen| {
        let mut area = recording(listened(blank(screen)));
        area.samples.known = Some(0);
        known(area, About::Draft, RECORDING)
    };
    give("known", recognized(Screen::Record));
    let recorded = |screen| known(recording(blank(screen)), About::Draft, RECORDING);
    give("", recorded(Screen::Recorded));
    give("known", recognized(Screen::Recorded));
    give("from-card", known(blank(Screen::Recorded), About::Draft, RECORDING));
    give("", recorded(Screen::More));
    give("known", recognized(Screen::More));
    give("", blank(Screen::RecordOptions));

    let looks = |is_on, count: u8, percent| {
        let mut area = tape(Screen::Decode { is_on });
        for at in 0..count {
            let protocol = [Protocol::Princeton, Protocol::Came, Protocol::Ansonic][usize::from(at % 3)];
            area.rows.hear(&heard(at, Some(protocol), 0x3F01 + u16::from(at), -500), Of::Recording);
        }
        area.samples.percent = percent;
        area
    };
    give("", looks(true, 0, 15));
    give("some", looks(true, 3, 40));
    give("all", looks(false, 3, 100));
    give("nothing", looks(false, 0, 100));

    let names = [("Portão da rua.sub", false), ("Tesla", true), ("Garagem.sub", false), ("Autosave", true)];
    give("opening", blank(Screen::Folder));
    give("", on_row(folder(blank(Screen::Folder), &names), 2));
    give("empty", folder(blank(Screen::Folder), &[]));
    let mut inside = folder(blank(Screen::Folder), &names[..1]);
    inside.inside = Text::of("Casa da praia");
    give("inside", inside);
    give("too-many", on_row(folder(blank(Screen::Folder), &[("Portão.sub", false); 70]), 100));

    let others = [315_000_000, 868_350_000, 433_920_000];
    give("", searched(true, &[], None));
    give("near", searched(true, &[], Some(433_657_000)));
    give("found", searched(false, &[], Some(433_657_000)));
    give("near-known", searched(false, &others, Some(433_906_000)));
    give("nothing", searched(false, &[], None));
    give("", Subghz { way: blank(Screen::Others).way, ..searched(false, &others, None) });
    give("", blank(Screen::FinderOptions));

    give("", blank(Screen::Repeater { is_on: false }));
    let several = |mut area: Subghz| {
        area.radio.listening.hop = Some(Strength(-700));
        area
    };
    give("several", several(blank(Screen::Repeater { is_on: false })));
    give("", blank(Screen::RepeaterOptions));
    give("", repeated(blank(Screen::Repeated)));
    give("empty", blank(Screen::Repeated));

    give("", blank(Screen::Options));
    give("lock", on_row(over(listening, Screen::Options), 10));
    give("", blank(Screen::Ignore));
    give("", listed(blank(Screen::Frequency(For::Listening))));
    give("begin", listed(blank(Screen::Frequency(For::Begin))));
    give("", listed(blank(Screen::AllFrequencies(For::Listening))));
    give("", dial(blank(Screen::TypeFrequency(For::Listening)), "433.920"));
    give("wrong", dial(blank(Screen::TypeFrequency(For::Listening)), "500.000"));
    give("", blank(Screen::Reset));
    give("", blank(Screen::Radio));
    give("gps", on_row(under(blank(Screen::Radio), SEEN), 5));
    let mut gone = blank(Screen::Radio);
    (gone.radio.module, gone.has_module) = (Module::Outside, Some(false));
    give("no-module", on_row(gone, 6));
    give("", in_region(blank(Screen::Region)));
    give("not-set", with(blank(Screen::Region), Sheet::no_region()));
    give("beyond", on_row(in_region(blank(Screen::Region)), 2));
    give("", in_region(blank(Screen::Bands)));
    give("not-set", with(blank(Screen::Bands), Sheet::no_region()));
    let mut used_up = in_region(blank(Screen::Bands));
    if let Sheet::Region { waits, .. } = &mut used_up.sheet {
        waits[0] = 12;
    }
    give("wait", used_up);
    give("", blank(Screen::Allow { is_wider: false }));
    give("wider", blank(Screen::Allow { is_wider: true }));
    give("", listed(blank(Screen::Lists)));
    give("", on_row(listed(blank(Screen::Own(List::Mine))), 1));
    give("hopping", on_row(listed(blank(Screen::Own(List::Hopping))), 2));
    give("", listed(blank(Screen::OwnFrequency(List::Mine, 433_075_000))));
    let nothing = Sheet::Frequencies { lists: Some(Lists::NONE), dial: None };
    give("empty", with(blank(Screen::Own(List::Mine)), nothing));
    give("", listed(blank(Screen::RemovedFrequency(List::Mine, 433_075_000))));
    give("", listed(blank(Screen::ChangingLists(ListEdit::Ours(false)))));

    for (words, barred) in [
        ("", Barred::Region),
        ("usual", Barred::Usual),
        ("no-region", Barred::NoRegion),
        ("out-of-reach", Barred::OutOfReach),
        ("time-up", Barred::TimeUp { minutes: 12 }),
    ] {
        give(words, trouble(Some(Why::Barred(barred)), Screen::Refused));
    }
    for (words, wrong) in [
        ("", Wrong::Missing),
        ("other-file", Wrong::OtherFile),
        ("newer", Wrong::Newer),
        ("unknown", Wrong::Unknown),
        ("numbers", Wrong::Value),
    ] {
        give(words, did_not_open(Some(wrong), ProblemCode::Damaged));
    }
    give("gone", did_not_open(None, ProblemCode::NotFound));
    let mut fault = did_not_open(Some(Wrong::Missing), ProblemCode::Damaged);
    fault.way.push(Place::new(Screen::Fault));
    give("", fault);

    give("", problem(Problem::sending(Some(&Why::NoModule), ProblemCode::Unsupported)));
    give("no-keys", problem(Problem::sending(None, ProblemCode::Unsupported)));
    give("not-sent", problem(Problem::sending(None, ProblemCode::Invalid)));
    give("gone", problem(Problem::sending(None, ProblemCode::NotFound)));
    give("radio", problem(Problem::radio(Some(&Why::NoRadio), ProblemCode::Damaged)));
    give("busy", problem(Problem::radio(None, ProblemCode::Busy)));
    give("modulation", problem(Problem::radio(Some(&Why::NoModulation), ProblemCode::Damaged)));
    give("modulation-wrong", problem(Problem::radio(Some(&Why::BadModulation), ProblemCode::Damaged)));
    let mut wrong_numbers = asked(Asked::Edit);
    wrong_numbers.was_refused(Asked::Edit, ProblemCode::Invalid);
    give("wrong-numbers", wrong_numbers);
    let again = Screen::Changing(Counter::Is(0x01F4));
    give("not-changed", problem(Problem::file(words::NOT_SAVED, ProblemCode::Failed).again(again)));
    give("not-here", problem(Problem::other(ProblemCode::NotFound)));
    let mut none = over(Screen::Signals, Screen::Problem);
    none.problem = Problem::nothing_heard();
    give("none-heard", none);
}
