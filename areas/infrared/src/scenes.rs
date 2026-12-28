// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up things in it, for the pictures.

use oxiflipper_design::{Alphabet, Key, Keyboard, LONGEST, Line, Scroll, Text};
use oxiflipper_files::Place;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_ports::Fault;
use oxiflipper_ui::{Both, Language};

use crate::{
    ASSETS, Gave, Infrared, Looks, Reason, Trouble,
    button::{Button, Kind},
    keys::{Called, Heard, Keys, Learned, Mark, Names, Slot, State},
    screen::{Again, Asked, Goal, Heading, Layer, Models, Naming, Pressed, Screen, Sent, Source, Used, Wanted, Write},
    words,
    work::{Given, How},
};

const TV: &str = "/ext/infrared/TV da sala.ir";
const AIR: &str = "/ext/infrared/Ar do quarto.ir";
/// The climates of a remote with more than one.
const CLIMATES: [&str; 6] = ["Off", "Cool_18", "Cool_21", "Cool_23", "Heat_23", "Heat_26"];

fn code(command: u32) -> Option<Message> {
    Message::new(Protocol::Samsung32, 7, command)
}

fn names(all: &[&str], state: State) -> Names {
    let mut names = Names::default();
    all.iter().for_each(|name| names.push(name, Mark::Signal { place: Place::START, state }));
    names
}

fn learned(kind: Kind, count: u32) -> Learned {
    let mut learned = Learned::new(kind);
    for heard in (0..count).filter_map(code).map(Heard::Known) {
        hear(&mut learned, heard);
    }
    learned
}

/// As for a person: one that nobody asked for has a number.
fn hear(learned: &mut Learned, heard: Heard) {
    if let Some(Slot::More(at)) = learned.hear(learned.next(), heard)
        && learned.has_no_name(at)
    {
        learned.number(at, Language::Portuguese);
    }
}

pub fn all(give: &mut dyn FnMut(&'static str, Infrared)) {
    let new = |screen, learned| Infrared::new(screen, Keys::Learned(learned));
    let saved = |screen, all: &[&str]| Infrared {
        path: Line::of(TV),
        ..Infrared::new(screen, Keys::Saved(names(all, State::Known)))
    };
    let recorded = || {
        let mut learned = Learned::new(Kind::Any);
        for (at, lengths) in [(0, 67), (1, 67), (2, 1024)] {
            hear(&mut learned, Heard::Recorded { at, lengths });
        }
        learned
    };
    let tv = Button::ALL.split_at(Button::OF_TV).0;
    let of_tv: [&str; Button::OF_TV] = core::array::from_fn(|at| tv[at].name());

    let root = |selected, waits| Infrared {
        is_rooted: true,
        ..new(Screen::Root { selected, waits: Some(waits) }, Learned::new(Kind::Tv))
    };
    give("", root(0, 0));
    give("waits", root(4, 3));
    give("", new(Infrared::kinds(Kind::Tv), Learned::new(Kind::Tv)));
    give("", new(Screen::SetIt, Learned::new(Kind::Air)));
    learning(give, &new, &recorded, &of_tv);
    naming(give, &new, &saved, &of_tv);
    remote(give, &saved, &of_tv);
    editing(give, &saved, &of_tv);
    universal(give);

    let options = |selected| new(Screen::Options { selected, is_looking: false }, Learned::new(Kind::Tv));
    give("", options(0));
    give("power", options(1));
    give("signals", options(3));
    let there =
        Screen::Done { heading: words::MODULE_THERE.into(), body: words::NOTHING.into(), then: Goal::Options(1) };
    give("module", new(there, Learned::new(Kind::Tv)));
    problems(give, &saved, &of_tv);
}

type New<'a> = &'a dyn Fn(Screen, Learned) -> Infrared;
type Saved<'a> = &'a dyn Fn(Screen, &[&str]) -> Infrared;
type Give<'a> = &'a mut dyn FnMut(&'static str, Infrared);

fn learning(give: Give<'_>, new: New<'_>, recorded: &dyn Fn() -> Learned, of_tv: &[&str]) {
    give("", new(Infrared::listen(0), Learned::new(Kind::Tv)));
    for (words, kind, count, selected) in [
        ("some", Kind::Tv, 3, 3),
        ("other", Kind::Any, 2, 2),
        ("send", Kind::Any, 2, 1),
        ("all", Kind::Sound, 9, 9),
        ("off", Kind::Air, 0, 0),
        ("air", Kind::Air, 1, 1),
        ("hear-as", Kind::Any, 0, 1),
    ] {
        give(words, new(Infrared::listen(selected), learned(kind, count)));
    }
    give("recorded", new(Infrared::listen(1), recorded()));
    give("more", new(Infrared::listen(0), Learned::more_for(&names(&of_tv[..6], State::Known))));
    give("again", new(Infrared::listen(0), Learned::again(&names(of_tv, State::Known), 0)));
    for (words, wrong) in [
        ("too-long", words::QUICK_TAP),
        ("missed", words::MISSED),
        ("unknown", words::UNKNOWN_SIGNAL),
        ("no-card", words::NEEDS_CARD),
    ] {
        let screen = Screen::Learn { selected: 3, sent: Sent::Nothing, wrong: Some(wrong.into()) };
        give(words, new(screen, learned(Kind::Tv, 3)));
    }

    let done = |selected| Screen::Learned { selected };
    give("", new(done(0), learned(Kind::Tv, 12)));
    give("one", new(done(2), learned(Kind::Any, 1)));
    let with_two = |mut learned: Learned| {
        for heard in (0..2).filter_map(code).map(Heard::Known) {
            hear(&mut learned, heard);
        }
        learned
    };
    let more = with_two(Learned::more_for(&names(&of_tv[..6], State::Known)));
    give("more", Infrared { path: Line::of(TV), ..new(done(0), more) });
    let again = with_two(Learned::again(&names(of_tv, State::Known), 0));
    give("again", Infrared { path: Line::of(TV), ..new(done(0), again) });

    let name = |made, taken, is_ready| {
        let made = Line::of(made);
        Screen::Names { source: Source::Learned, selected: 0, made, taken, is_ready }
    };
    give("", new(name("TV 25-12-2026 14.32", 0, true), learned(Kind::Tv, 12)));
    give("taken", new(name("Air 25-12-2026 14.32", 0b11, true), learned(Kind::Air, 6)));
    give("wait", new(name("", 0, false), learned(Kind::Tv, 12)));
    let what = Naming::Remote(Source::Learned);
    let keyboard = Infrared::keyboard("").with_suggestion("TV 25-12-2026 14.32");
    give("", new(Screen::Typing { what, keyboard }, learned(Kind::Tv, 12)));
    let mut taken = Infrared::keyboard("TV da sala");
    taken.offer("TV da sala 2");
    give("taken", new(Screen::Typing { what, keyboard: taken }, learned(Kind::Tv, 12)));
    let writing = Screen::Writing(Write::New(Source::Learned), Line::of("TV da sala"));
    give("", new(writing, learned(Kind::Tv, 12)));
}

fn naming(give: Give<'_>, new: New<'_>, saved: Saved<'_>, of_tv: &[&str]) {
    let naming = |what| Screen::Naming { what, selected: 0, is_looked_up: true };
    give("", new(naming(Naming::New(0)), learned(Kind::Any, 1)));
    let mut found = learned(Kind::Any, 1);
    found.suggest(0, "Vol_up");
    give("library", new(naming(Naming::New(0)), found));
    let mut taken = Learned::more_for(&names(of_tv, State::Known));
    code(1).map(Heard::Known).into_iter().for_each(|heard| hear(&mut taken, heard));
    taken.suggest(0, "Vol_up");
    give("library-taken", new(naming(Naming::New(0)), taken));
    let mut air = learned(Kind::Air, 7);
    air.call(0, Called::Own);
    give("air", new(naming(Naming::New(0)), air));
    let last = Screen::Naming { what: Naming::New(0), selected: Button::OF_TV + 1, is_looked_up: true };
    give("last", new(last, learned(Kind::Any, 1)));
    give("rename", saved(naming(Naming::Key(0)), &of_tv[..12]));

    let empty = || Keyboard::new(Alphabet::Name, LONGEST);
    let typing = |what, text: &str| Screen::Typing { what, keyboard: empty().with_text(text).unwrap_or_else(empty) };
    give("", new(typing(Naming::New(0), "Netflix"), learned(Kind::Any, 1)));
    give("rename", saved(typing(Naming::Key(0), "Netflix"), of_tv));
    let long = "The button that turns on the light of the balcony and all of the others too";
    give("", saved(Screen::TooLong { at: 0 }, &[long]));
}

fn remote(give: Give<'_>, saved: Saved<'_>, of_tv: &[&str]) {
    let pad = |layer| Screen::Pad { layer, pressed: None };
    give("", saved(Screen::Opening { then: Goal::Remote }, &[]));
    for (words, layer) in [("", Layer::First), ("more", Layer::More), ("arrows", Layer::Arrows)] {
        give(words, saved(pad(layer), of_tv));
    }
    let few = [Button::VolumeUp, Button::VolumeDown, Button::Power, Button::Up].map(Button::name);
    for (words, layer) in [("few", Layer::First), ("few-more", Layer::More), ("few-arrows", Layer::Arrows)] {
        give(words, saved(pad(layer), &few));
    }
    for (first, second, kind) in [
        ("lights", None, Kind::Lights),
        ("fan", Some("fan-more"), Kind::Fan),
        ("player", Some("player-more"), Kind::Player),
    ] {
        let mut all = [""; Button::OF_TV];
        let asked = kind.asks_for();
        all.iter_mut().zip(asked).for_each(|(name, button)| *name = button.name());
        let all = &all[..asked.len()];
        let layer = if kind == Kind::Player { Layer::Arrows } else { Layer::First };
        give(first, saved(pad(layer), all));
        if let Some(second) = second {
            give(second, saved(pad(Layer::More), all));
        }
    }
    let keys = |selected| Screen::Keys { selected, sent: Sent::Nothing };
    give("", saved(keys(1), of_tv));
    give("sent", saved(Screen::Keys { selected: 1, sent: Sent::Done }, of_tv));
    give("last", saved(keys(4), &of_tv[..3]));
    give("empty", saved(keys(0), &[]));
    give("too-many", saved(keys(99), &["Key"; 101]));

    let pressed = |key, at| Some(Pressed { key, at, is_held: false });
    let air = |at, pressed, button| Infrared {
        path: Line::of(AIR),
        used: Used { button, climate: Some(at) },
        ..saved(Screen::Climate { at, pressed }, &CLIMATES)
    };
    give("", air(2, None, None));
    give("sent", air(5, pressed(Key::Up, 5), Some(5)));
    give("off", air(3, None, Some(0)));
    let sending = Screen::Sending { what: Wanted::Named(Text::of("Power")), how: How::Times(3) };
    give("", saved(sending, &[]));
    let code = Message::new(Protocol::Nec, 4, 8).map(|message| Wanted::Given(Given::Message(message)));
    code.into_iter().for_each(|what| give("code", saved(Screen::Sending { what, how: How::Times(1) }, &[])));
    let sent = |is_stopped, number| Infrared {
        gave: Gave { number, ..Gave::default() },
        ..saved(Screen::Sent { is_stopped }, &[])
    };
    give("", sent(false, 3));
    give("stopped", sent(true, 3));
    give("stopped-early", sent(true, 0));
    give("", saved(Screen::Asked(Asked::List { name: Text::default(), from: 1 }), &[]));
}

fn editing(give: Give<'_>, saved: Saved<'_>, of_tv: &[&str]) {
    let mixed = |screen| {
        let mut all = names(&of_tv[..2], State::Known);
        for (name, state) in [("Netflix", State::Raw), ("YouTube", State::Raw), ("Globoplay", State::Broken)] {
            all.push(name, Mark::Signal { place: Place::START, state });
        }
        Infrared { keys: Keys::Saved(all), ..saved(screen, &[]) }
    };
    let raw = 2;
    let looks = code(2).map(Looks::Known);
    let timings = Some(Looks::Raw { frequency: 38_000, lengths: 67 });
    let damaged = Trouble { reason: Reason::Damaged, line: Some(152) };

    give("", saved(Screen::Details { scroll: Scroll::default() }, of_tv));
    give("mixed", mixed(Screen::Details { scroll: Scroll::default() }));
    give("", saved(Screen::Edit { selected: 0 }, of_tv));
    give("favorite", saved(Screen::Edit { selected: 2 }, of_tv));
    give("", saved(Screen::EditKeys { selected: 0 }, of_tv));
    give("broken", mixed(Screen::EditKeys { selected: raw + 2 }));
    give("empty", saved(Screen::EditKeys { selected: 0 }, &[]));
    give("", saved(Screen::Order { selected: 1, carried: None }, of_tv));
    give("carried", saved(Screen::Order { selected: 3, carried: Some(1) }, of_tv));

    let key = |at, looks| Screen::Key { at, selected: 0, is_sending: false, looks };
    give("", mixed(key(0, looks)));
    give("raw", mixed(key(raw, timings)));
    give("broken", mixed(key(raw + 2, Some(Looks::Broken(damaged)))));
    give("", mixed(Screen::Carrier { at: raw, selected: 3, now: 38_000 }));
    let details = |at, looks| Screen::KeyDetails { at, looks, scroll: Scroll::default() };
    give("", mixed(details(0, looks)));
    give("raw", mixed(details(raw, timings)));
    give("broken", mixed(details(raw + 2, Some(Looks::Broken(damaged)))));
    give("wait", mixed(details(0, None)));
    give("", mixed(Screen::DeleteKey { at: 0, selected: 0 }));

    for (words, heading, body) in [
        ("", words::SAVED, words::IN_REMOTES),
        ("read", words::READ, words::NOTHING),
        ("renamed", words::RENAMED, words::NOTHING),
        ("deleted", words::DELETED, words::NOTHING),
    ] {
        give(words, saved(Screen::Done { heading: heading.into(), body: body.into(), then: Goal::Remote }, of_tv));
    }
}

fn universal(give: Give<'_>) {
    let library = |screen, file: &str| {
        let mut all = Names::default();
        for (name, count) in [("Power", 324), ("Vol_up", 212), ("Vol_dn", 208), ("Mute", 160)] {
            all.push(name, Mark::Group(count));
        }
        Infrared {
            path: Line::from_format(format_args!("{ASSETS}{file}")),
            from: Goal::Universal(0),
            ..Infrared::new(screen, Keys::Library(all))
        }
    };
    let tv = |screen| library(screen, "tv.ir");
    give("", tv(Screen::Universal { selected: 0 }));
    give("", tv(Screen::Library { selected: 0 }));
    give("favorite", library(Screen::Library { selected: 4 }, "digital_sign.ir"));
    let models = |model: &str| {
        let mut models = Models::default();
        models.change(Line::of(model), 80);
        models.until(87)
    };
    let trying = |model: &str| Screen::Trying { at: 0, from: 1, sent: 86, to: None, models: models(model) };
    give("", tv(trying("LG 32LB5600")));
    give("no-model", tv(trying("")));
    give("", tv(Screen::NoneWorked { at: 0 }));
    let tried =
        |selected| Screen::Tried { at: 0, number: 86, selected, is_sending: false, models: models("LG 32LB5600") };
    give("", tv(tried(0)));
    give("tested", tv(tried(1)));
    give("signal", tv(tried(3)));
    give("projector", library(trying("Epson EB-S41"), "projectors.ir"));
    give("some", Infrared { path: Line::of(TV), ..tv(Screen::SavedSome) });
    let source = Source::Library { at: 0, number: 86 };
    let made = Line::of("TV 25-12-2026 14.32");
    give("library", tv(Screen::Names { source, selected: 1, made, taken: 0, is_ready: true }));
}

fn problems(give: Give<'_>, saved: Saved<'_>, of_tv: &[&str]) {
    let words = |words: Both| Heading::Words(words.into());
    let problem = |heading, reason, line, again| Screen::Problem {
        heading,
        trouble: Trouble { reason, line },
        before: Goal::Leave,
        again,
    };
    give("", saved(problem(words(words::DOES_NOT_OPEN), Reason::NotInfrared, Some(1), None), &[]));
    for (name, heading, reason, line) in [
        ("newer", words(words::DOES_NOT_OPEN), Reason::Newer, Some(2)),
        ("gone", words(words::NOT_FOUND), Reason::Gone, None),
        ("late", words(words::NOT_SENT), Reason::Late, None),
        ("pin", words(words::NOT_SENT), Reason::PinInUse, None),
        ("power", words(words::NO_POWER), Reason::NoPower(Fault::Charging), None),
        ("not-heard", words(words::NOT_LISTENING), Reason::NoEar, None),
        ("changed", words(words::NOT_SAVED), Reason::Changed, None),
        ("damaged", Heading::Damaged(11), Reason::Damaged, Some(152)),
        ("not-sendable", Heading::Damaged(11), Reason::NotSendable, Some(152)),
        ("long", Heading::Damaged(11), Reason::TooLong, Some(152)),
    ] {
        give(name, saved(problem(heading, reason, line, None), of_tv));
    }
    for (name, heading, reason, again) in [
        ("late-pad", words::NOT_SENT, Reason::Late, Again::Send { key: Key::Up, at: 1 }),
        ("taken", words::IN_USE, Reason::Taken, Again::Name(Naming::Key(0), Line::of("Mute"))),
        ("not-saved", words::NOT_SAVED, Reason::Unsaid, Again::Save(Write::New(Source::Learned), Line::of("TV"))),
    ] {
        give(name, saved(problem(words(heading), reason, None, Some(again)), of_tv));
    }
    let missing = problem(words(words::LIBRARY_MISSING), Reason::Gone, None, None);
    let path = Line::from_format(format_args!("{ASSETS}tv.ir"));
    give("library", Infrared { path, ..saved(missing, &[]) });
    let trouble = Trouble { reason: Reason::Damaged, line: Some(152) };
    give("", saved(Screen::Why { trouble, before: Goal::Leave, scroll: Scroll::default() }, of_tv));
}
