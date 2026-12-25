// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up signals in it. The ones that send are not here, because only a key or a program begins them.

use oxiflipper_design::{Alphabet, Dial, Keyboard, Line, Text};
use oxiflipper_ports::{Band, Barred, Region};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{Code, Extra, New, Owner, Pace, Preset, Protocol, Radio, Remote, Secret, Strength};

use crate::{
    About, Asked, Counter, Fault, For, Heard, Kind, List, ListEdit, Lists, Of, Opened, Options, Place, Problem, Screen,
    Sent, Subghz, Typing, What, Why, Wrong, words,
};

const WHEN: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 30, second: 4 };
const PATH: &str = "/ext/subghz/Casa/Portão da rua.sub";

fn blank(screen: Screen) -> Subghz {
    Subghz::new(Place::new(screen), &Options::default())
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
    Heard { at, protocol, tail, maker: None, strength: Strength(strength), is_again: false }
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
    for _ in 0..2 {
        area.rows.hear(&Heard { is_again: true, ..heard(0, Some(Protocol::Princeton), 0x3F01, -480) }, Of::Air);
    }
    area
}

fn known(mut area: Subghz, about: About, kind: Option<Kind>) -> Subghz {
    if about == About::File {
        area.path = Line::of(PATH);
    }
    let radio = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None };
    area.opened = kind.map(|kind| Opened { radio, kind, when: WHEN });
    area.opened_of = Some((about, 0));
    area
}

fn simple() -> Option<Kind> {
    let pace = Pace { pulse: 400, guard: Some(30) };
    let code = Code::new(Protocol::Princeton, 24, 0x5C_3F01)?.with(Extra::Pace(pace));
    Some(Kind::Code { code, secret: Secret::None, mode: 0 })
}

/// One whose counter moves, and that has more than one button.
fn rolling() -> Option<Kind> {
    let secret = Secret::Maker(Owner::HCS101);
    let remote = Remote { serial: 0x1A_3F01, button: 2, counter: Some(0x01F3) };
    let code = New { protocol: Protocol::KeeLoq, bits: 64, remote, seed: None }.code(&secret).ok()?;
    Some(Kind::Code { code, secret, mode: 0 })
}

const RECORDING: Option<Kind> = Some(Kind::Recording { milliseconds: 3_200, pulses: 1_284 });

fn recording(mut area: Subghz) -> Subghz {
    for at in 0..90_u32 {
        let loud = if at % 14 < 6 { -520 } else { -930 };
        area.samples.add(Strength(loud - (at % 7) as i16 * 9), 1 + at);
    }
    area
}

fn typing(mut area: Subghz, keyboard: Keyboard) -> Subghz {
    area.typing = Some(Typing::Letters(keyboard));
    area
}

fn dial(mut area: Subghz, text: &str) -> Subghz {
    area.typing = Some(Typing::Digits(Dial::new(text)));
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
    area.naming.name = Text::of("Garagem");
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
    area.lists = Some(lists);
    area
}

fn in_region(mut area: Subghz) -> Subghz {
    let band = |from, to, duty| Some(Band { from, to, power: 12, duty });
    let bands = [band(433_050_000, 434_790_000, 50), band(868_150_000, 868_550_000, 10), None, None, None, None];
    area.region = Some(Some(Region { country: *b"BR", bands }));
    area
}

fn folder(mut area: Subghz, names: &[(&str, bool)]) -> Subghz {
    names.iter().for_each(|(name, is_folder)| area.folder.push(name, *is_folder));
    area.folder.is_read = true;
    area
}

pub(crate) fn each(give: &mut dyn FnMut(&'static str, Subghz)) {
    let file = |screen| known(blank(screen), About::File, simple());
    let rolls = |screen| known(blank(screen), About::File, rolling());
    let listening = Screen::Listen { is_on: true };
    let stopped = Screen::Listen { is_on: false };

    give("", blank(Screen::Signals));
    give("", blank(listening));
    give("quiet", Subghz { is_quiet: true, ..blank(listening) });
    give("outside", Subghz { is_outside: true, ..blank(listening) });
    give("some", listened(blank(listening)));
    give("stopped", on_row(listened(blank(stopped)), 4));
    let mut full = listened(blank(stopped));
    full.rows.fill(true);
    give("full", full);

    let found = || known(listened(over(listening, Screen::Found)), About::Heard, simple());
    give("", found());
    give("send", on_row(found(), 1));
    let mut unknown = known(listened(over(listening, Screen::Found)), About::Heard, None);
    (unknown.heard, unknown.opened_of) = (3, Some((About::Heard, 3)));
    give("unknown", unknown);
    give("", known(listened(over(listening, Screen::Removed)), About::Heard, simple()));

    let naming = |screen| {
        let mut area = known(listened(over(listening, screen)), About::Heard, simple());
        area.naming.taken = Some(0);
        area.naming.name = Text::of("Garagem");
        area
    };
    let letters = || Keyboard::new(Alphabet::File, 64);
    give("", naming(Screen::Names(About::Heard)));
    give("made", on_row(naming(Screen::Names(About::Heard)), 3));
    give("", typing(naming(Screen::TypeName(About::Heard)), letters()));
    let mut taken = letters();
    taken.offer("Garagem 2");
    give("taken", typing(naming(Screen::TypeName(About::Heard)), taken));
    give("", naming(Screen::Saving(About::Heard)));
    give("", naming(Screen::Saved));

    give("", known(blank(Screen::Gate), About::File, None));
    give("", file(Screen::Gate));
    let done = |mut area: Subghz| {
        area.way.top_mut().sent = Sent::Done;
        area
    };
    give("after", done(file(Screen::Gate)));
    let tape = |screen| known(blank(screen), About::File, RECORDING);
    give("", tape(Screen::Gate));
    give("after", done(tape(Screen::Gate)));
    give("", rolls(Screen::Buttons));
    give("", file(Screen::Done(Asked::Send { times: 1 })));

    let asked = |asked| file(Screen::Asked(asked));
    give("listen", asked(Asked::Listen));
    let mut half = asked(Asked::Record { seconds: 10 });
    half.samples.percent = 40;
    give("record", half);
    give("open", asked(Asked::Facts));
    give("save", asked(Asked::Save));
    give("listen", file(Screen::Done(Asked::Listen)));
    give("record", file(Screen::Done(Asked::Record { seconds: 10 })));
    give("open", file(Screen::Done(Asked::Facts)));
    give("save", file(Screen::Done(Asked::Save)));

    give("", file(Screen::Details(About::File)));
    give("rolling", rolls(Screen::Details(About::File)));
    give("recording", tape(Screen::Details(About::File)));
    give("heard", known(listened(over(listening, Screen::Details(About::Heard))), About::Heard, simple()));
    give("", rolls(Screen::Edit(About::File)));
    give("recording", tape(Screen::Edit(About::File)));
    give("heard", known(listened(over(listening, Screen::Edit(About::Heard))), About::Heard, simple()));
    give("", rolls(Screen::Counter));
    give("", rolls(Screen::Moves));
    for (words, mode) in [("", 0), ("in-turn", 1), ("leaps", 2), ("stays", 6)] {
        give(words, rolls(Screen::Move(mode)));
    }
    let hex = |text: &str| Keyboard::new(Alphabet::Hex, 4).with_lengths(&[4]).with_text(text);
    give("", Subghz { typing: hex("01F3").map(Typing::Letters), ..rolls(Screen::TypeCounter) });
    give("", rolls(Screen::FarAhead));
    give("", rolls(Screen::Changing(Counter::Is(0x01F4))));

    give("begin", blank(Screen::Record));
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

    give("", blank(Screen::Options));
    give("", blank(Screen::Ignore));
    give("", listed(blank(Screen::Frequency(For::Listening))));
    give("begin", listed(blank(Screen::Frequency(For::Begin))));
    give("", listed(blank(Screen::AllFrequencies(For::Listening))));
    give("", dial(blank(Screen::TypeFrequency(For::Listening)), "433.920"));
    give("wrong", dial(blank(Screen::TypeFrequency(For::Listening)), "500.000"));
    give("", blank(Screen::Reset));
    give("", blank(Screen::Radio));
    give("", in_region(blank(Screen::Region)));
    give("not-set", Subghz { region: Some(None), ..blank(Screen::Region) });
    give("", in_region(blank(Screen::Bands)));
    give("", blank(Screen::Allow { is_wider: false }));
    give("wider", blank(Screen::Allow { is_wider: true }));
    give("", listed(blank(Screen::Lists)));
    give("", on_row(listed(blank(Screen::Own(List::Mine))), 1));
    give("hopping", on_row(listed(blank(Screen::Own(List::Hopping))), 2));
    give("empty", Subghz { lists: Some(Lists::NONE), ..blank(Screen::Own(List::Mine)) });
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
        give(words, did_not_open(Some(wrong), ProblemCode::Invalid));
    }
    give("gone", did_not_open(None, ProblemCode::NotFound));
    give("not-read", did_not_open(None, ProblemCode::Failed));
    let mut fault = did_not_open(Some(Wrong::Missing), ProblemCode::Invalid);
    fault.way.push(Place::new(Screen::Fault));
    give("", fault);

    give("", problem(Problem::sending(Some(&Why::NoModule), ProblemCode::Unsupported)));
    give("no-keys", problem(Problem::sending(None, ProblemCode::Unsupported)));
    give("gone", problem(Problem::sending(None, ProblemCode::NotFound)));
    give("radio", problem(Problem::radio(Some(&Why::NoRadio), ProblemCode::Failed)));
    give("no-card", problem(Problem::file(words::NOT_SAVED, ProblemCode::NoCard).again(Screen::Saving(About::File))));
    give("not-changed", problem(Problem::file(words::NOTHING_CHANGED, ProblemCode::Failed)));
    give("not-here", problem(Problem::other(ProblemCode::NotFound)));
}
