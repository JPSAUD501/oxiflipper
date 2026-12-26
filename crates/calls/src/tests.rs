// SPDX-License-Identifier: GPL-3.0-only

use std::{format, string::String, vec, vec::Vec};

use oxiflipper_design::{
    Action, Animation, Axis, Bytes, Canvas, Content, Detail, Details, Dial, Dialing, Drawing, Fact, Found, Frame,
    Graph, Icon, Journey, Key, List, Marks, Message, Moment, Name, Pad, Page, Picture, Progress, Question, Reached,
    Reading, Row, Scroll, Side, Signal, Tabs, Text, Touch, Turn, Value, View,
};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{
    About, App, Ban, Battery, Both, By, Change, Clock, ContactKey, DateTime, Deed, End, Ending, Glow, Group, Hours,
    KeyRole, Kind, Language, Lasts, License, Missing, NOTES, News, Note, OldFile, Order, Origin, Over, Part, Pin,
    Pitch, Refusal, Rgb, Right, Rights, SAMPLES, STROKES, Scene, Stroke, Through, Trouble, Try, Typed, Units, Which,
    WireTalk, With, hid,
    ibutton::{Command, Speed},
    rfid::{
        Card as Tag, Demodulation, Protocol, em4305,
        t5577::{self, Block, Page as Half},
    },
    signal::Pulse,
};
use proptest::prelude::*;

use crate::{
    Answer, Beats, Called, Card, DESK, Did, Ends, Event, KeyUse, LONGEST_NEWS, Learned, Many, Packed, REQUEST, Reader,
    Request, RfidUse, Said, Tune, Use, WireAnswer, WireUse, Wish, Writer, Written, put_refusal, read_samples,
    read_strokes,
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

fn called(event: Event<'_>, clock: Clock) -> Called<'_> {
    let reached = Some(Reached { at: (12, 70_000), steps: -1, pages: 2, follows: true });
    let battery = Battery { percent: Some(80), is_charging: true };
    let (language, units, turn) = (Language::Portuguese, Units::Imperial, Turn::Portrait);
    Called { now: 77, language, units, name: "Flipper", turn, clock, battery, reached, event }
}

fn each_event() -> Vec<Vec<u8>> {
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
    let events = events.into_iter().map(|event| as_bytes(called(event, CLOCK)));
    let events = events.chain(clocks.map(|clock| as_bytes(called(Event::Wake, clock))));
    let news = each_news();
    let news = news.iter().filter_map(Learned::of).map(|learned| {
        let mut room = [0; LONGEST_NEWS];
        as_bytes(called(Event::News(Packed::new(learned, &mut room).expect("it is short")), CLOCK))
    });
    events.chain(news).collect()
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
    let requests = requests.map(as_bytes).into_iter().chain(deeds.map(|deed| as_bytes(Request::Tell(deed))));
    requests.chain(each_use()).collect()
}

const PULSES: &[Pulse] = &[Pulse::low(240), Pulse::high(Pulse::LONGEST), Pulse::low(0)];
const PARTS: [Part; 14] = [
    Part::Infrared,
    Part::SubGhz,
    Part::Nfc,
    Part::Rfid,
    Part::ContactKey,
    Part::Usb,
    Part::Bluetooth,
    Part::Pins,
    Part::I2c,
    Part::Spi,
    Part::Serial,
    Part::OneWire,
    Part::Power,
    Part::Terminal,
];

fn tag() -> Tag {
    Tag::new(Protocol::HidProx, &vec![0xA5; Protocol::HidProx.size()]).expect("it has all of its bytes")
}

fn each_refusal() -> Vec<Refusal> {
    let missing = [Missing::Radio, Missing::Card, Missing::Computer, Missing::Chip, Missing::File];
    let bans = [Ban::Key, Ban::Person, Ban::Region, Ban::Locked];
    let others = [Refusal::NotPossible, Refusal::Damaged, Refusal::Overloaded, Refusal::File(Trouble::Full)];
    let by = PARTS.into_iter().map(By::App).chain([By::Module, By::Other]).map(Refusal::InUse);
    let bans = Right::ALL.into_iter().map(Ban::Right).chain(bans).map(Refusal::NotAllowed);
    by.chain(bans).chain(missing.map(Refusal::Missing)).chain(others).collect()
}

fn each_news() -> Vec<News<'static>> {
    let mut news = vec![
        News::Ended(Part::Rfid, Ending::Whole),
        News::Ended(Part::Rfid, Ending::Stopped),
        News::Progress(Part::Rfid, 40),
        News::Pulses(Part::Rfid, PULSES),
        News::Silence(Part::Infrared),
        News::Gone(Part::ContactKey),
        News::Field(Part::Rfid, Some(125_000)),
        News::Field(Part::Rfid, None),
        News::Tag(std::boxed::Box::leak(tag().into())),
        News::ContactKey(ContactKey::Dallas([1, 2, 3, 4, 5, 6, 7, 8])),
        News::ContactKey(ContactKey::Cyfral(0x1234)),
        News::ContactKey(ContactKey::Metakom(0x1234_5678)),
        News::Broken(Part::OneWire, 0),
        News::Served(Part::ContactKey),
        News::Told(0x4E, &[1; 16]),
    ];
    let tries = [Try::Nothing, Try::Other, Try::Refused, Try::Part, Try::Slow];
    news.extend(tries.map(|how| News::Tried(Part::Rfid, how)));
    news.extend(each_refusal().into_iter().map(|refusal| News::Ended(Part::Rfid, Ending::Refused(refusal))));
    news.extend(PARTS.map(|part| News::Lost(part, Refusal::Missing(Missing::Radio))));
    news
}

/// Each thing that an app can do with the hardware, and what the answers to them have.
fn each_use() -> Vec<Vec<u8>> {
    let (tag, field) = (tag(), Demodulation::Psk.field());
    let block = |page, at| Block { page, at, data: 0x1234_5678 };
    let blocks = [block(Half::First, 3), block(Half::Second, 1)];
    let (first, words) = (tag.t5577().expect("it has one"), Tag::new(Protocol::Em4100, &[1; 5]));
    let words = words.and_then(|card| card.em4305()).expect("it has one");
    let mut work = vec![
        RfidUse::Read,
        RfidUse::Be(tag),
        RfidUse::Write(tag),
        RfidUse::WriteT5577 { image: first, old: None, new: Some(7) },
        RfidUse::WatchField,
        RfidUse::HoldField(125_000),
        RfidUse::ReadOnly(Demodulation::Ask),
        RfidUse::ReadOnly(Demodulation::Psk),
        RfidUse::Record { file: "a.psk.raw", field },
        RfidUse::Play { file: "a.psk.raw", lasts: Lasts::UntilStopped },
        RfidUse::Listen(field),
        RfidUse::Ask { field, count: 3 },
        RfidUse::BePulses { count: 2048, lasts: Lasts::Times(9) },
        RfidUse::WriteEm4305(words),
        RfidUse::WriteBlocks { blocks: Many::new(&blocks), password: Some(7) },
        RfidUse::LockBlock { block: blocks[0], password: None },
    ];
    let lasts = [Lasts::Once, Lasts::Times(3), Lasts::WhileHeld, Lasts::UntilStopped];
    work.extend(lasts.map(|lasts| RfidUse::SendPulses { count: 300, lasts }));
    let keys = [ContactKey::Dallas([7; 8]), ContactKey::Cyfral(1), ContactKey::Metakom(2)];
    let keys = keys.map(|key| KeyUse::Be(KeyRole::Key(key))).into_iter().chain([
        KeyUse::Read,
        KeyUse::Save("a.ibtn"),
        KeyUse::Write(KeyRole::File("a.ibtn")),
    ]);
    let commands = [
        Command { code: 0xBE, takes: 0, says: &[0x50, 5], is_addressed: false },
        Command { code: 0xF0, takes: 2, says: &[7; 32], is_addressed: true },
    ];
    let talk = |speed, pause| WireTalk { speed, has_reset: pause == 0, pause };
    let mut wires = vec![
        WireUse::Talk { how: talk(Speed::Regular, 0), write: &[0xCC, 0xBE], read: 9 },
        WireUse::Talk { how: talk(Speed::Overdrive, 100_000), write: &[], read: 512 },
        WireUse::Bit { bit: true, speed: Speed::Tm01x },
        WireUse::Next { which: Which::All, after: None },
        WireUse::Next { which: Which::Family(0x28), after: Some([1; 8]) },
        WireUse::Next { which: Which::Alarmed, after: None },
        WireUse::Be { pin: Pin::W1, number: [9; 8], knows_overdrive: true, commands: Many::new(&commands) },
        WireUse::Answer { code: 0xBE, says: &[1, 2] },
    ];
    let pins = [
        Pin::A7,
        Pin::A6,
        Pin::A4,
        Pin::B3,
        Pin::B2,
        Pin::C3,
        Pin::Swc,
        Pin::Sio,
        Pin::Tx,
        Pin::Rx,
        Pin::C1,
        Pin::C0,
        Pin::W1,
    ];
    wires.extend(pins.map(WireUse::Open));
    let uses = PARTS.map(Use::Stop).into_iter().chain([Use::KeepSending(Part::Rfid)]);
    let uses = uses.chain(work.into_iter().map(Use::Rfid)).chain(keys.map(Use::ContactKey));
    let uses = uses.chain(wires.into_iter().map(Use::OneWire)).map(|work| {
        let mut room = [0; REQUEST];
        as_bytes(Request::Use(Packed::new(work, &mut room).expect("it is short")))
    });
    let answers = [WireAnswer::Done, WireAnswer::Bit(true), WireAnswer::Chip(None), WireAnswer::Chip(Some([3; 8]))];
    let refusals = each_refusal().into_iter().map(Some).chain([None]).map(|refusal| {
        let mut bytes = [0; 16];
        let mut to = Writer::new(&mut bytes);
        put_refusal(&mut to, refusal);
        let length = to.finish().expect("it is short");
        bytes[..length].to_vec()
    });
    let uses = uses.chain([as_bytes(Request::Pulses(Many::new(PULSES)))]);
    uses.chain(answers.map(as_bytes)).chain(refusals).collect()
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
    let found = [each_event(), each_request(), each_did(), screens, vec![card]].map(hash);
    assert_eq!(
        found,
        ["97f8baf3", "6d01044a", "df50ab35", "17a5090f", "69a84cce"],
        "what it hears, asks for, did and shows, and its card"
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

/// What is read back has no row of its own, so it is compared as whoever uses it sees it.
#[test]
fn what_an_app_does_with_the_hardware_crosses_as_it_is() {
    let tag = tag();
    let commands = [
        Command { code: 0xBE, takes: 0, says: &[0x50, 5], is_addressed: false },
        Command { code: 0xF0, takes: 2, says: &[7; 32], is_addressed: true },
    ];
    let image = Tag::new(Protocol::Em4100, &[1; 5]).and_then(|card| card.em4305()).expect("it has one");
    let blocks = tag.t5577().expect("it has one");
    let commands = Many::new(&commands);
    for work in [
        Use::Rfid(RfidUse::Be(tag)),
        Use::Rfid(RfidUse::WriteT5577 { image: blocks, old: Some(1), new: None }),
        Use::Rfid(RfidUse::WriteEm4305(image)),
        Use::OneWire(WireUse::Be { pin: Pin::C0, number: [1, 2, 3, 4, 5, 6, 7, 8], knows_overdrive: false, commands }),
    ] {
        assert_eq!(Reader::new(&as_bytes(work)).take(), Ok(work));
    }
    let mut pulses = [Pulse::low(1); 3];
    let bytes = as_bytes(Many::new(PULSES));
    let crossed = Reader::new(&bytes).take::<Many<'_, Pulse>>().expect("they were just written");
    assert_eq!(crossed.collect(&mut pulses[..2]), None);
    assert_eq!(crossed.collect(&mut pulses).as_deref(), Some(PULSES));
    // A count that says more than is there, and an image that does not say how long it is.
    assert!(Reader::new(&bytes[..bytes.len() - 1]).take::<Many<'_, Pulse>>().is_err());
    assert!(Reader::new(&as_bytes(Many::new(&[0_u32; 3]))).take::<t5577::Image>().is_err());
    assert!(Reader::new(&as_bytes(Many::new(&[0_u32; 3]))).take::<em4305::Image>().is_err());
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
    let messages = [each_did(), each_request(), vec![card()]].concat();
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
        if let Ok(Request::Use(work)) = Reader::new(&message).take() {
            let _ = work.open();
        }
        let _ = Card::read(&message);
    });
}
