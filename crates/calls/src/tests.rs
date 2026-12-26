// SPDX-License-Identifier: GPL-3.0-only

use std::{format, string::String, vec, vec::Vec};

use oxiflipper_design::{
    Action, Animation, Axis, Bytes, Canvas, Content, Detail, Details, Dial, Dialing, Drawing, Fact, Found, Frame,
    Graph, Icon, Journey, Key, List, Marks, Message, Moment, Name, Pad, Page, Picture, Progress, Question, Reached,
    Reading, Row, Scroll, Side, Signal, Tabs, Text, Touch, Turn, Value, View,
};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{
    About, App, Ban, Battery, Both, By, Change, Clock, DateTime, Deed, End, Ending, Glow, Group, Hours, Kind, Language,
    Lasts, License, Missing, NOTES, News, Note, OldFile, Order, Origin, Over, Part, Pin, Pitch, Radio, Refusal, Rgb,
    Right, Rights, SAMPLES, STROKES, Scene, Stroke, Through, Tuning, Typed, Units, With, hid,
    infrared::{self, Raw},
    signal::{Carrier, Pulse},
    subghz::{self, Code, Extra, Maker, Pace, Preset, Protocol, Quality, Step, Strength},
};
use proptest::prelude::*;

use crate::{
    Answer, Beats, Called, Card, DESK, Did, Ends, Event, Heard, OnAir, Reader, Request, Rest, Said, Tune, Wish, Writer,
    Written, read_samples, read_strokes,
    view::{ICONS, ICONS_OF, put_view, scroll_of, show},
    wire::Crosses,
};

const TURNS: [Turn; 3] = [Turn::Landscape, Turn::LeftHanded, Turn::Portrait];
const LONG: &str =
    "Um nome que não cabe em linha nenhuma, nem com as letras mais estreitas: illllllllllllllllllllllllli";
const DOTS: Drawing<'static> = match Drawing::of(9, 9, &[0x55; 18]) {
    Some(drawing) => drawing,
    None => panic!("9 by 9 dots take 18 bytes"),
};

const MOVING: Animation<'static> = match Animation::of(9, 9, &[0x55; 54], 80) {
    Some(animation) => animation,
    None => panic!("three times 9 by 9 dots take 54 bytes"),
};

/// The least that a screen has besides its content, and the most.
fn both(content: Content<'_>, each: &mut dyn FnMut(&View<'_>)) {
    each(&View::new("Portão", content));
    each(&View {
        tabs: Some(Tabs { icons: &[Icon::Gate, Icon::Tv, Icon::Card], selected: 1 }),
        action: Some(Action::hold("Abrir").sends()),
        back: Some("Parar"),
        more: Some("Mais"),
        left: Some(Action::press("Voltar")),
        held: Some(Action::hold("Botões")),
        right: Some(Action::press("Salvar").commits()),
        ..View::new(Name(LONG), content)
    });
}

/// Every kind of screen, and in them every part that one can have.
fn each_screen(icons: &[Icon], each: &mut dyn FnMut(&View<'_>)) {
    let mut say = |content: Content<'_>| both(content, each);
    let details = [
        Detail::None,
        Detail::Text(LONG.into()),
        Detail::News("novo".into()),
        Detail::Choice("Sim".into()),
        Detail::Switch(true),
        Detail::Chosen(false),
        Detail::More,
        Detail::Carried,
        Detail::Strength(2),
    ];
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let detail = details[at % details.len()];
        show(match at % 4 {
            3 => Row::new(Name("Praia"), Action::press("Abrir")).held(Action::hold("Usar").sends()).picture(&DOTS),
            0 => Row::new(Name(LONG), Action::press("Abrir")).detail(detail).animation(MOVING),
            1 => Row::of(Action::hold("Enviar").sends()).icon(icons[at % icons.len()]).detail(detail),
            _ => Row::fact("Bits", "24").detail(detail),
        });
    };
    let message = |picture| Message { picture, heading: "Lendo", body: LONG, progress: None };
    for (count, selected) in [(1, 0), (icons.len() * 3, 0), (icons.len() * 3, 70), (60_000, 59_999)] {
        let list = List { count, selected, row: &row, empty: None };
        say(Content::List(list));
        say(Content::Menu(list));
    }
    let empty = Some(message(Picture::Dolphin));
    say(Content::List(List { count: 0, selected: 0, row: &row, empty }));
    for icon in icons {
        say(Content::Message(message(Picture::Icon(*icon))));
    }
    let pins: Vec<(u8, &str)> = (1..=18).map(|pin| (pin, "Dado")).collect();
    for picture in [
        Picture::Emitting(Icon::Radio),
        Picture::Receiving(Icon::Card),
        Picture::Large(&DOTS),
        Picture::Moving(MOVING),
        Picture::Number("07:30"),
        Picture::Pins(&pins),
        Picture::Pins(&[(9, "3,3 V")]),
    ] {
        say(Content::Message(message(picture)));
        say(Content::Invite(message(picture)));
    }
    for progress in [Progress::Known(40), Progress::Paused(70), Progress::Unknown] {
        say(Content::Message(Message { progress: Some(progress), ..message(Picture::Icon(Icon::Update)) }));
    }
    say(Content::Journey(Journey { heading: "Quase", body: "Não desligue", percent: 80 }));
    say(Content::Loading("Procurando"));
    let answers = [Action::press("Manter"), Action::hold("Apagar").commits()];
    for selected in 0..2 {
        let (icon, thing, answers) = (Icon::Trash, Name("Casa"), &answers);
        say(Content::Question(Question { icon, thing, words: "O arquivo fica", by: "Claude", answers, selected }));
        say(Content::Question(Question { icon, thing, words: "", by: "", answers, selected }));
        say(Content::Found(Found { icon: Icon::Card, thing: Name(LONG), actions: answers, selected }));
    }
    let pair = Axis::Pair(Some(Side::once("Mudo")), Some(Side::shows("Mais")));
    let other = Axis::Pair(Some(Side::repeated("Canal")), Some(Side::held("Mouse")));
    for pressed in Key::ALL.map(Some).into_iter().chain([None]) {
        let center = Action::at_once("Ligar").sends();
        say(Content::Pad(Pad { vertical: Axis::Adjust("Volume"), horizontal: pair, center, pressed }));
        say(Content::Pad(Pad { vertical: other, horizontal: Axis::Adjust("Canal"), center, pressed }));
    }
    let facts = [Fact::new("Modo", "Frio"), Fact { name: "Vento", value: LONG, sideways: true }];
    for pressed in [Some(Key::Up), None] {
        say(Content::Value(Value { number: "23", facts: &facts, state: "Ligado", sends: true, pressed }));
    }
    let mut dial = Dial::new("433.92");
    dial.press(Key::Right);
    say(Content::Dial(Dialing { dial: &dial, unit: "MHz", note: "Não pode" }));
    let mut time = Dial::new("+07:30").with_words(&["AM", "PM"], 1);
    for _ in 0..6 {
        say(Content::Dial(Dialing { dial: &time, unit: "", note: "" }));
        time.press(Key::Right);
    }
    time = Dial::new("-5");
    time.press(Key::Left);
    say(Content::Dial(Dialing { dial: &time, unit: "°C", note: "" }));
    for lines in [0, 3] {
        let (one, other) = (Scroll::down(lines), Scroll::down(lines));
        let facts = [facts[0], facts[1], facts[0], facts[1], facts[0]];
        say(Content::Details(Details { facts: &facts, scroll: &one }));
        let text = LONG.repeat(4);
        say(Content::Page(Page::new(&text, &other)));
        let part = Page {
            notes: "Script",
            before: 70_000,
            after: 9,
            mark: Some(70_003),
            state: "Novo abaixo",
            ..Page::of(Reading::Columns(&text), &other)
        };
        say(Content::Page(part));
    }
    let byte = |at: usize| (at % 7 != 3).then_some(at as u8);
    let name = |from: usize| Text::from_format(format_args!("P{}", from / 4 % 100));
    let named: &dyn Fn(usize) -> Text<8> = &name;
    for (count, name) in [(3, None), (90, Some(named)), (100_001, None), (100_001, Some(named))] {
        let bytes = Bytes { count, byte: &byte, name };
        for (at, steps, pages) in [(0, 0, 0), (0, 3, 1), (usize::MAX, 0, 0), (usize::MAX, -9, -2), (70_003, 100, -2)] {
            let scroll = Scroll::end();
            scroll.reach(Reached { at: (1, at), steps, pages, follows: true });
            say(Content::Page(Page { mark: Some(70_010), ..Page::of(Reading::Bytes(bytes), &scroll) }));
        }
    }
    for marks in [None, Some(Marks { every: 2, since: 1 })] {
        say(Content::Graph(Graph { number: "433.92", unit: "MHz", samples: &[3, 9, 80, 12, 7], threshold: 45, marks }));
    }
    say(Content::Drawing(&|canvas| canvas.draw_large(&DOTS, 20, 20)));
}

fn written(view: &View<'_>, turn: Turn) -> Vec<u8> {
    let mut desk = [0; DESK];
    let mut to = Writer::new(&mut desk);
    put_view(&mut to, view, turn, 0);
    let length = to.finish().unwrap_or_else(|| panic!("{view:?} does not cross"));
    desk[..length].to_vec()
}

fn draw(view: &View<'_>, turn: Turn) -> Frame {
    let mut frame = Frame::new();
    view.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
    frame
}

fn as_bytes<'a>(value: impl Crosses<'a>) -> Vec<u8> {
    let mut desk = [0; DESK];
    let mut to = Writer::new(&mut desk);
    to.put(value);
    let length = to.finish().expect("it is short");
    desk[..length].to_vec()
}

#[test]
fn every_kind_of_screen_crosses() {
    each_screen(&ICONS, &mut |view| {
        for turn in TURNS {
            let scroll = scroll_of(view).cloned().unwrap_or_default();
            let mut crossed = None;
            show(&written(view, turn), &scroll, &mut |view| crossed = Some(draw(view, turn))).expect("a screen");
            assert!(crossed.expect("one").strips().eq(draw(view, turn).strips()), "{view:?}, {turn:?}");
        }
    });
}

struct Sample;

impl App for Sample {
    const ABOUT: About = About {
        id: "sample",
        name: Both { english: "Sample", portuguese: "Exemplo" },
        purpose: Both { english: "Shows a card", portuguese: "Mostra um cartão" },
        group: Group::Tools,
        folder: "sample",
        old_folder: Some("old/sample"),
        origin: Origin::Follows {
            source: "https://example.com",
            authors: "Someone",
            license: License::Mit,
            notice: "",
        },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);
    const ICON: Option<Drawing<'static>> = Some(DOTS);
    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/sample.save", to: "best.txt" });
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, _: &mut dyn FnMut(&View<'_>)) {}

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

const CLOCK: Clock = Clock {
    time: DateTime::from_seconds(1_798_214_400),
    millisecond: 250,
    hours: Hours::Day,
    order: Order::YearMonthDay,
};

fn each_event() -> Vec<Vec<u8>> {
    let reached = Some(Reached { at: (12, 70_000), steps: -1, pages: 2, follows: true });
    let mut events = vec![
        Event::Open { file: Some("/ext/nfc/Casa.nfc"), random: 0xDEAD_BEEF },
        Event::Open { file: None, random: 1 },
        Event::Back,
        Event::Answered(Answer::Text("a")),
        Event::Answered(Answer::Name("b")),
        Event::Answered(Answer::File("c/d.txt")),
        Event::Answered(Answer::Nothing),
        Event::Wake,
        Event::Pause,
        Event::Look,
        Event::Leave,
        Event::Answered(Answer::Hex(&[0xCA, 0xFE])),
        Event::Answered(Answer::Number(433_920)),
        Event::Answered(Answer::Number(-5)),
        Event::Answered(Answer::OneOf { file: "c/d.txt", left: 31 }),
        Event::Answered(Answer::Secret("s")),
        Event::ClockSet,
        Event::Samples,
        Event::Strokes { from: 70_000, most: 32 },
        Event::Pulses { part: Part::SubGhz, most: 32 },
        Event::Heard(Rest(b"heard")),
    ];
    for end in [End::Whole, End::Stopped, End::Lost, End::NotAllowed] {
        events.push(Event::Answered(Answer::Typed(Typed { end, count: 70_000, left_out: 2 })));
    }
    for key in Key::ALL {
        let touches = [Touch::Press(key), Touch::Repeat(key), Touch::Hold(key), Touch::Release(key)];
        events.extend(touches.map(|touch| Event::Touch { touch, is_ok: key == Key::Ok }));
    }
    let clocks = [
        Clock { time: DateTime::from_seconds(1), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear },
        Clock { hours: Hours::Half { midnight: 12 }, order: Order::MonthDayYear, ..CLOCK },
        CLOCK,
    ];
    let battery = Battery { percent: Some(80), is_charging: true };
    let called = |event, clock| {
        let (language, units, turn) = (Language::Portuguese, Units::Imperial, Turn::Portrait);
        Called { now: 77, language, units, name: "Flipper", turn, clock, battery, reached, event }
    };
    let events = events.into_iter().map(|event| as_bytes(called(event, CLOCK)));
    events.chain(clocks.map(|clock| as_bytes(called(Event::Wake, clock)))).collect()
}

fn each_request() -> Vec<Vec<u8>> {
    let notes = [Note::new(Pitch::hertz(440), 200), Note::held(Pitch::key(60)).at(40).fading()];
    let (one, other) = (&mut [0; _], &mut [0; _]);
    let requests = [
        Request::List { folder: "loja", from: 300 },
        Request::Read { name: "Livro.txt", from: 70_000, most: 512 },
        Request::Save { name: "Livro.txt", over: Over::Nothing },
        Request::Save { name: "Livro.txt", over: Over::Itself },
        Request::Piece(b"Tipo"),
        Request::Keep,
        Request::Rename { name: "a", to: "b" },
        Request::Delete { name: "a" },
        Request::Size { name: "a" },
        Request::Write { name: "a", at: 70_000, bytes: b"novo" },
        Request::Add { name: "a", bytes: b"fim" },
        Request::Replace { name: "a", to: "b" },
        Request::Make { name: "a", size: 70_000 },
        Request::Play(Tune::new(&notes, one)),
        Request::PlayNext(Tune::new(&notes[..1], other)),
        Request::Stream { rate: 44_100 },
        Request::Silence,
        Request::Light(Some(Glow::new(Rgb::new(1, 2, 3)).holding_charge())),
        Request::Light(None),
        Request::Blink { color: Rgb::RED, milliseconds: 300 },
        Request::Vibrate(Beats::new(&[300, 50])),
        Request::Backlight(Some(40)),
        Request::RandomBytes { most: 256 },
        Request::Stop(Part::Infrared),
        Request::KeepSending(Part::SubGhz),
        Request::OnAir(Rest(b"asked")),
    ];
    let kinds = [Kind::SubGhz, Kind::Rfid, Kind::Nfc, Kind::Infrared, Kind::ContactKey];
    let with_kind = [
        Deed::Looked,
        Deed::Read,
        Deed::Saved,
        Deed::SavedTyped,
        Deed::Used,
        Deed::UsedTyped,
        Deed::Wrote,
        Deed::AddedKey,
        Deed::HeardReader,
        Deed::Recorded,
    ];
    let deeds = [Deed::FoundFrequency, Deed::Bridged, Deed::LoggedIn, Deed::Typed, Deed::Ran, Deed::Played, Deed::Won];
    let deeds = kinds.map(Deed::Looked).into_iter().chain(with_kind.map(|deed| deed(Kind::Nfc))).chain(deeds);
    requests.map(as_bytes).into_iter().chain(deeds.map(|deed| as_bytes(Request::Tell(deed)))).collect()
}

fn each_did() -> Vec<Vec<u8>> {
    let wishes = [
        Wish::Text { title: "Texto", longest: 64, text: "oi" },
        Wish::Name { title: "Nome", ends: ".txt", name: "Casa", own: Some("loja/Casa.txt") },
        Wish::File { title: "Abrir", ends: ".txt", empty: "Nenhum" },
        Wish::Browse {
            title: "Abrir",
            ends: Ends::new(&[".sub", ".nfc"]).expect("two are few"),
            empty: "Nenhum",
            top: "/ext",
            at: Some("/ext/subghz/Casa.sub"),
        },
        Wish::Hex { title: "Chave", least: 4, most: 8, bytes: &[1, 2, 3, 4] },
        Wish::Number { title: "Vezes", least: -1, most: 99, number: 5, unit: "x" },
        Wish::Exact { title: "Texto", longest: 255, text: " oi " },
        Wish::Secret { title: "Senha", longest: 63 },
        Wish::Several { title: "Juntar", ends: Ends::default(), empty: "Nenhum", top: "/ext", most: 32 },
        Wish::Type { title: "Digitar", through: Through::Cable, count: 70_000 },
        Wish::Type { title: "Digitar", through: Through::Bluetooth, count: 1 },
    ];
    let signals = [
        Signal::Done,
        Signal::Failed,
        Signal::Working,
        Signal::Sending,
        Signal::Attention,
        Signal::Waiting,
        Signal::Alarm,
        Signal::ByteOut,
        Signal::ByteIn,
        Signal::ByteBroken,
    ];
    let others = [Did::Stay, Did::Progress, Did::Moved, Did::Felt, Did::Keys, Did::Opened, Did::Returned, Did::Closed];
    let all = others.into_iter().chain(signals.map(Did::Says)).chain(wishes.map(Did::Ask));
    all.map(as_bytes).collect()
}

fn each_on_air() -> Vec<Vec<u8>> {
    let (carrier, lasts) = (Carrier { frequency: 38_000, duty: 330_000 }, Lasts::Times(3));
    let message = infrared::Message::new(infrared::Protocol::Nec42Ext, 0x0123_4567 >> 1, 0x89AB).expect("a button");
    let on = Tuning::new(433_920_000, Preset::Am650);
    let packets = Tuning { radio: Radio::Outside, ..Tuning::new(868_350_000, Preset::MSK_99K) };
    let (radio, file) = (Radio::Inside, "/ext/subghz/Gate.sub");
    let code = Code::new(Protocol::Princeton, 24, 0x0012_3456).expect("a code");
    let extras = [
        Extra::None,
        Extra::Pace(Pace { pulse: 390, guard: Some(30) }),
        Extra::Maker(Maker { name: subghz::Name::new("BFT"), seed: Some(5) }),
        Extra::Seed(None),
        Extra::Checksum(9),
        Extra::More(70_000),
        Extra::FirstHalf(u64::MAX),
        Extra::Rest(1),
        Extra::Held(70_000),
        Extra::Long([7; 14]),
    ];
    let codes = extras.map(|extra| OnAir::SendCode { code: code.with(extra), on, lasts });
    let lengths = crate::Row::new(&[9000, 4500, 560]).expect("three are few");
    let pulses = [Pulse::high(350), Pulse::low(Pulse::LONGEST)];
    let pulses = crate::Row::new(&pulses).expect("two are few");
    let keys = [subghz::Key::Ok, subghz::Key::Up, subghz::Key::Down, subghz::Key::Left, subghz::Key::Right];
    let presses = keys.map(|key| OnAir::PressFile { file, key, step: Step::By(-2), radio, lasts });
    let others = [
        OnAir::SendInfrared { message, lasts: Lasts::WhileHeld },
        OnAir::SendRaw { carrier, lengths, lasts, goes_on: true },
        OnAir::MakeInfrared { carrier, lasts: Lasts::UntilStopped },
        OnAir::ListenInfrared,
        OnAir::ListenInfraredRaw { silence: 150_000 },
        OnAir::SendPulses { pulses, on, lasts, goes_on: false },
        OnAir::SendPacket { bytes: b"hello", on: packets, lasts: Lasts::Once },
        OnAir::MakeRadio { on: Tuning { preset: Preset::Fm476, ..on }, lasts },
        OnAir::SendFile { file, radio: Radio::Chosen, lasts },
        OnAir::PressFile { file, key: subghz::Key::Ok, step: Step::AroundZero, radio, lasts },
        OnAir::Buttons { file },
        OnAir::Listen { on: Tuning { preset: Preset::Am270, ..on } },
        OnAir::ListenRaw { on: Tuning { preset: Preset::Fm238, ..on }, silence: 10_000 },
        OnAir::ListenForPackets { on: packets },
        OnAir::Strength { on },
        OnAir::MaySend { frequency: 433_920_000 },
        OnAir::Region,
        OnAir::Frequency { at: 300 },
        OnAir::Preset { at: 3 },
        OnAir::Has(Radio::Outside),
        OnAir::Mirror(Some(Pin::C3)),
        OnAir::Mirror(None),
    ];
    codes.into_iter().chain(presses).chain(others).map(as_bytes).collect()
}

fn each_heard() -> Vec<Vec<u8>> {
    let message = infrared::Message::new(infrared::Protocol::Sirc20, 5, 6).expect("a button");
    let lengths = [9000, 4500, 0, 127, 128, u32::MAX];
    let raw = Raw::new(Carrier { frequency: 56_000, duty: 500_000 }, &lengths).expect("a signal");
    let code = Code::new(Protocol::KeeLoq, 64, 5).expect("a code");
    let part = Part::SubGhz;
    let refusals = [
        Refusal::InUse(By::App(Part::Spi)),
        Refusal::InUse(By::Module),
        Refusal::InUse(By::Other),
        Refusal::Missing(Missing::Radio),
        Refusal::Missing(Missing::File),
        Refusal::NotAllowed(Ban::Right(Right::Radio)),
        Refusal::NotAllowed(Ban::Key),
        Refusal::NotAllowed(Ban::Person),
        Refusal::NotAllowed(Ban::Region),
        Refusal::NotAllowed(Ban::Locked),
        Refusal::NotAllowed(Ban::Airtime { minutes: 12 }),
        Refusal::NotPossible,
        Refusal::Damaged,
        Refusal::Overloaded,
    ];
    let news = [
        News::Ended(part, Ending::Whole),
        News::Ended(part, Ending::Stopped),
        News::Progress(part, 40),
        News::Infrared(infrared::Signal::Known(message)),
        News::Infrared(infrared::Signal::Raw(raw)),
        News::Pulses(part, &[Pulse::high(5)]),
        News::Silence(Part::Infrared),
        News::Code(&code, Strength(-512)),
        News::Packet(b"hello", Strength(-900), Quality(12)),
        News::Broken(part, 0),
    ];
    let refused = refusals
        .into_iter()
        .flat_map(|refusal| [News::Ended(part, Ending::Refused(refusal)), News::Lost(part, refusal)]);
    news.into_iter().chain(refused).map(|news| as_bytes(Heard::of(news).expect("it crosses"))).collect()
}

fn card() -> Vec<u8> {
    let card = const { Written::of::<Sample>("2.1", "Someone else") };
    card.bytes[..card.length.into()].to_vec()
}

/// An app that was built years ago writes these bytes, and reads them. When this fails a message is not what it was: the
/// new form needs a number of its own, and [`VERSION`](crate::VERSION) goes up.
#[test]
fn what_version_1_says_stays_as_it_is() {
    let mut screens = Vec::new();
    each_screen(&ICONS[..ICONS_OF[0]], &mut |view| screens.push(written(view, Turn::Landscape)));
    // The version of this firmware is in it, which is another one with each release.
    let made_for = env!("CARGO_PKG_VERSION").as_bytes();
    let mut card = card();
    let at = card.windows(made_for.len()).position(|bytes| bytes == made_for).expect("it is there");
    card.splice(at - 2..at + made_for.len(), []);
    let hash = |messages: Vec<Vec<u8>>| {
        let messages: Vec<&[u8]> = messages.iter().map(Vec::as_slice).collect();
        sha256(&messages)[..4].iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let found = [each_event(), each_request(), each_did(), screens, vec![card], each_on_air(), each_heard()].map(hash);
    assert_eq!(
        found,
        ["8b97ed1b", "c3a5eb89", "df50ab35", "ba388f5a", "69a84cce", "5867de49", "7f8eeee4"],
        "what it hears, asks for, did and shows, its card, and what it asks and hears of the radio"
    );
}

/// What the speaker is asked to play is what the app gave, and never more than it can take.
#[test]
fn notes_and_samples_cross_as_they_are() {
    let notes: Vec<Note> = (0..2 * NOTES).map(|at| Note::new(Pitch::key(at as u8), at as u16).at(at as u8)).collect();
    let room = &mut [0; _];
    let tune = as_bytes(Request::Play(Tune::new(&notes, room)));
    let Ok(Request::Play(tune)) = Reader::new(&tune).take() else { panic!("it is a tune") };
    assert_eq!(tune.notes().collect::<Vec<_>>(), notes[..NOTES]);

    let samples: Vec<u8> = (0..SAMPLES as i16 + 1).flat_map(|at| (at * -60).to_le_bytes()).collect();
    let mut into = [0; SAMPLES];
    assert_eq!(read_samples(&samples[..6], &mut into), Ok(3));
    assert_eq!(into[..4], [0, -60, -120, 0]);
    assert!(read_samples(&samples[..5], &mut into).is_err());
    assert!(read_samples(&samples, &mut into).is_err());
}

#[test]
fn strokes_cross_as_they_are_and_never_more_than_there_is_room_for() {
    let mut strokes = vec![
        Stroke::Letter('ã'),
        Stroke::Letter('\n'),
        Stroke::Key(hid::Modifiers::LEFT_CTRL | hid::Modifiers::RIGHT_ALT, hid::Key::F12),
        Stroke::Media(hid::Media::GLOBE),
        Stroke::Rest(u16::MAX),
    ];
    strokes.resize(STROKES, Stroke::Letter('🐬'));
    let mut bytes = [0; crate::LONGEST_STROKES];
    let mut to = Writer::new(&mut bytes);
    to.many(&strokes, STROKES);
    let length = to.finish().expect("the longest ones fit");
    let mut into = [Stroke::Rest(0); STROKES];
    assert_eq!(read_strokes(&bytes[..length], &mut into), Ok(&strokes[..]));
    assert!(read_strokes(&bytes[..length], &mut into[1..]).is_err());
    assert!(read_strokes(&bytes[..length - 1], &mut into).is_err());
}

/// The keyboards of the firmware count on a question that has an answer.
#[test]
fn a_question_without_an_answer_is_none() {
    let hex = |least, most, bytes| Wish::Hex { title: "", least, most, bytes };
    let number = |least, most| Wish::Number { title: "", least, most, number: 0, unit: "" };
    let secret = |longest| Wish::Secret { title: "", longest };
    let several = |most| Wish::Several { title: "", ends: Ends::default(), empty: "", top: "/ext", most };
    let is_asked = |wish| {
        let mut bytes = as_bytes(Did::Ask(wish));
        bytes.extend([0; 4]);
        Said::read(&bytes).is_ok()
    };
    for wish in [hex(1, 32, &[7; 32]), hex(4, 4, &[]), number(i32::MIN, i32::MAX), secret(255), several(32)] {
        assert!(is_asked(wish), "{wish:?}");
    }
    let bad_bytes = [hex(0, 4, &[]), hex(5, 4, &[]), hex(1, 33, &[]), hex(1, 2, &[7; 3])];
    for wish in bad_bytes.into_iter().chain([number(5, 4), secret(0), secret(256), several(0), several(33)]) {
        assert!(!is_asked(wish), "{wish:?}");
    }
}

#[test]
fn a_card_says_what_the_app_says() {
    let bytes = card();
    let card = Card::read(&bytes).expect("the compiler wrote it");
    let about = Sample::ABOUT;
    assert_eq!((card.id, card.folder, card.old_folder), (about.id, about.folder, about.old_folder));
    assert_eq!(card.old_file, Some(("apps/Games/sample.save", "best.txt")));
    let words = |both: Both<&'static str>| [both.english, both.portuguese];
    assert_eq!([card.name.english, card.name.portuguese], words(about.name));
    assert_eq!([card.purpose.english, card.purpose.portuguese], words(about.purpose));
    assert_eq!(card.group, about.group);
    assert_eq!((card.version, card.maker), ("2.1", "Someone else"));
    assert_eq!((card.after, card.source), (Some("Someone"), Some("https://example.com")));
    assert_eq!((card.license, card.rights), (Some(License::Mit), Sample::RIGHTS));
    assert_eq!(card.icon.map(|icon| icon.bits().to_vec()), Some(DOTS.bits().to_vec()));
}

/// A name that lies about itself in the question whether the app may run, and a folder that is somebody else's.
#[test]
fn a_card_with_a_name_that_lies_is_none() {
    let right = card();
    let with = |old: &str, new: &str| {
        let at = right.windows(old.len()).position(|bytes| bytes == old.as_bytes()).expect("it is there");
        let mut bytes = right.clone();
        bytes[at..at + old.len()].copy_from_slice(new.as_bytes());
        bytes
    };
    for (old, new) in
        [("Sample", "Sam\nle"), ("Sample", " ample"), ("sample", "../nfc"), ("sample", "a/samp"), ("Games", "..//.")]
    {
        assert!(Card::read(&with(old, new)).is_err(), "{new:?}");
    }
    assert!(Card::read(&with("Sample", "Simple")).is_ok());
}

/// Whatever is on the desk is read, and drawn if it says that it is a screen. Nothing there may stop the device.
#[test]
fn no_bytes_from_an_app_stop_the_firmware() {
    let mut screens = Vec::new();
    each_screen(&ICONS, &mut |view| screens.push(written(view, Turn::Landscape)));
    let messages = [each_did(), each_request(), vec![card()], each_on_air(), each_heard()].concat();
    // Most of what decides something is at the start of a message.
    let place = prop_oneof![(0_usize..40), (0_usize..DESK)];
    let changes = prop::collection::vec((place, prop_oneof![any::<u8>(), Just(0), Just(0xFF)]), 0..6);
    let reached = Reached { at: (12, 0), steps: 0, pages: 0, follows: false };
    let reached = as_bytes(reached);
    let strategy = (
        (any::<prop::sample::Index>(), any::<prop::sample::Index>(), changes, 0..DESK),
        prop::collection::vec((0..reached.len(), any::<u8>()), 0..4),
    );
    proptest!(ProptestConfig::with_cases(10_000), |((screen, message, changes, cut) in strategy.0, wrong in strategy.1)| {
        let change = |bytes: &[u8]| {
            let mut bytes = bytes.to_vec();
            for (at, byte) in &changes {
                if let Some(place) = bytes.get_mut(*at) {
                    *place = *byte;
                }
            }
            bytes.truncate(if cut % 4 == 0 { cut } else { DESK });
            bytes
        };
        let scroll = Scroll::default();
        let mut reached = reached.clone();
        wrong.iter().for_each(|(at, byte)| reached[*at] = *byte);
        if let Ok(reached) = Reader::new(&reached).take() {
            scroll.reach(reached);
        }
        let screen = change(screen.get(&screens));
        for turn in TURNS {
            let _ = show(&screen, &scroll, &mut |view| {
                draw(view, turn);
            });
        }
        let message = change(message.get(&messages));
        let _ = Said::read(&message).map(|said| format!("{said:?}"));
        let _ = Reader::new(&message).take::<Request<'_>>();
        let _ = Card::read(&message);
        let _ = Reader::new(&message).take::<OnAir<'_>>().map(|ask| format!("{ask:?}"));
        let _ = Reader::new(&message).take::<Heard<'_>>().map(|heard| format!("{heard:?}"));
    });
}
