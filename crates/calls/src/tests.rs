// SPDX-License-Identifier: GPL-3.0-only

use std::{format, string::String, vec, vec::Vec};

use oxiflipper_design::{
    self as design, Action, Animation, Axis, Bytes, Canvas, Content, Detail, Details, Dial, Dialing, Drawing, Edit,
    Face, Fact, Found, Frame, Graph, Hold, Icon, Journey, Key, List, Marks, Message, Moment, Name, Pad, Page, Picture,
    Portrait, Progress, Question, Reached, Reading, Row, Scroll, Side, Signal, Tabs, Text, Touch, Turn, Value, View,
};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{
    About, App, AppIdentity, Ban, Battery, BluetoothProfile, BluetoothRole, BluetoothService, Both, By, Change, Clock,
    Command, Crypt, DateTime, Deed, End, Ending, Fact as KitFact, Family, Glow, Group, Hours, Kind, Language, License,
    LogLevel, Missing, NOTES, NamedBy, Naming, News, Note, OldFile, Order, Origin, Over, Part, Pitch, Refusal, Rgb,
    Right, Rights, SAMPLES, STROKES, Scene, Stroke, Through, Typed, Units, With, Word,
    bluetooth::{
        self, Address, AddressKind, Beacon, Characteristic, Pace, Power, Properties, ReportReference, Security, Size,
        Uuid,
    },
    hid::{self, AppAddress},
};
use proptest::prelude::*;

use crate::{
    Answer, Asks, Bad, Beats, Called, Card, Computer, DESK, Did, Ends, Event, KeyUse, NfcRequest, OnAir, OnBluetooth,
    PutOwn, Reader, Request, Rest, RfidUse, RoleBytes, Said, Told, Tune, WireUse, Wired, Wish, Writer, Written,
    put_air_news, put_computer_news, put_news, put_nfc_news, put_pin_news, read_samples, read_strokes,
    view::{ICONS, ICONS_OF, put_view, scroll_of, show},
    wire::Crosses,
};

mod air;
mod cards;
mod computer;
mod nfc;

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

/// From whichever part it is.
pub fn put_any(news: News<'_>, to: &mut Writer<'_>) -> bool {
    [put_air_news, put_nfc_news, put_pin_news, put_computer_news].into_iter().any(|put: PutOwn| put(news, to))
}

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
        note: Some(Name(LONG).into()),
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
        Detail::Level(40),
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
        Picture::Portrait(Portrait { level: 27, face: Face::Angry }),
        Picture::Goes(design::Scene::Listens(Icon::Radio, 3)),
        Picture::Ended(design::Ending::Half, design::Scene::Copies),
        Picture::Rings("07:30"),
        Picture::Act(design::Act::Balances(Icon::Card)),
        Picture::Hold(Hold::KeyReader),
        Picture::Holding(Hold::Card),
    ] {
        say(Content::Message(message(picture)));
        say(Content::Invite(message(picture)));
    }
    for progress in [Progress::Known(40), Progress::Paused(70), Progress::Unknown, Progress::Left(30)] {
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
        say(Content::Value(Value {
            number: "23",
            facts: &facts,
            state: "Ligado",
            is_off: false,
            sends: true,
            pressed,
        }));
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

pub fn as_bytes<'a>(value: impl Crosses<'a>) -> Vec<u8> {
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
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio).with(Right::Card).with(Right::Pins).with(Right::Terminal);
    const COMMAND: Option<Command> =
        Some(Command::new("sample", "<what>", "Shows a card").with_parts(&[Word::new("list", "", "All of them")]));
    const IS_LED: bool = true;
    const ICON: Option<Drawing<'static>> = Some(DOTS);
    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/sample.save", to: "best.txt" });
    const SCENES: &'static [Scene] = &[];
    const EXPLAINS: &'static [Family] = &[Family::Felica, Family::PicoPass];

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
        Event::Answered(Answer::Date([1945, 12, 31])),
        Event::Answered(Answer::Time([23, 59])),
        Event::ClockSet,
        Event::Samples,
        Event::Strokes { from: 70_000, most: 32 },
        Event::CardChanged,
        Event::News(Rest::FOLLOWS),
        Event::Explain { file: "/ext/nfc/Casa.nfc" },
        Event::Pulses { part: Part::SubGhz, most: 32 },
    ];
    for end in [End::Whole, End::Stopped, End::Lost, End::NotAllowed] {
        events.push(Event::Answered(Answer::Typed(Typed { end, count: 70_000, left_out: 2 })));
    }
    for key in Key::ALL {
        let touches = [Touch::Press(key), Touch::Repeat(key), Touch::Hold(key), Touch::Release(key)];
        events.extend(touches.map(|touch| Event::Touch { touch, is_ok: key == Key::Ok }));
    }
    let typed = (0..=0x7F).filter_map(Touch::typed).chain([Touch::Letter('ã')]);
    events.extend(typed.map(|touch| Event::Touch { touch, is_ok: touch == Touch::Edit(Edit::Save) }));
    let clocks = [
        Clock { time: DateTime::from_seconds(1), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear },
        Clock { hours: Hours::Half { midnight: 12 }, order: Order::MonthDayYear, ..CLOCK },
        CLOCK,
    ];
    let battery = Battery { percent: Some(80), is_charging: true };
    let called = |event, clock| {
        let (language, units, turn) = (Language::Portuguese, Units::Imperial, Turn::Portrait);
        let naming = Naming { by: NamedBy::Words, is_word_first: false };
        Called { now: 77, language, units, name: "Flipper", turn, clock, battery, naming, reached, event }
    };
    let events = events.into_iter().map(|event| as_bytes(called(event, CLOCK)));
    events.chain(clocks.map(|clock| as_bytes(called(Event::Wake, clock)))).collect()
}

/// Those that all of the hardware has in common, and then those of each part.
fn each_news() -> Vec<Vec<u8>> {
    let refusals = [
        Refusal::InUse(By::App(Part::Usb)),
        Refusal::InUse(By::Module),
        Refusal::InUse(By::Other),
        Refusal::Missing(Missing::Chip),
        Refusal::Missing(Missing::Driver),
        Refusal::NotAllowed(Ban::Right(Right::Keyboard)),
        Refusal::NotAllowed(Ban::Key),
        Refusal::NotAllowed(Ban::Locked),
        Refusal::NotAllowed(Ban::Airtime { minutes: 12 }),
        Refusal::NotPossible,
        Refusal::Damaged,
        Refusal::Overloaded,
        Refusal::Card(oxiflipper_kit::nfc::Trouble::Gone),
        Refusal::Broken,
    ];
    let news = [
        News::Connected(Part::Bluetooth, true),
        News::Bytes(Part::Bluetooth, 1, b"oi"),
        News::Broken(Part::Bluetooth, 1),
        News::Lamps(hid::Lamps { caps_lock: true, ..Default::default() }),
        News::Ended(Part::Beacon, Ending::Whole),
        News::Ended(Part::Pins, Ending::Stopped),
        News::Ended(Part::Power, Ending::Refused(Refusal::Overloaded)),
    ];
    let lost = refusals.map(|refusal| News::Lost(Part::I2c, refusal));
    let common = news.iter().chain(&lost).map(news_as_bytes);
    common
        .chain(air::each_news())
        .chain(nfc::each_news())
        .chain(cards::each_news())
        .chain(computer::each_news())
        .chain(crate::wires::tests::each_news())
        .collect()
}

/// They are read as an app hears them that has every right.
pub fn news_as_bytes(news: &News<'_>) -> Vec<u8> {
    let mut desk = [0; DESK];
    let mut to = Writer::new(&mut desk);
    assert!(put_news(news, put_any, &mut to), "{news:?}");
    let length = to.finish().expect("it is short");
    let told: Told<'_> = Reader::new(&desk[..length]).take().expect("it was just written");
    assert_eq!(told.tell::<Sample, _>(|heard| assert_eq!(heard, *news)), Ok(Some(())));
    desk[..length].to_vec()
}

fn each_request() -> Vec<Vec<u8>> {
    let notes = [Note::new(Pitch::hertz(440), 200), Note::held(Pitch::key(60)).at(40).fading()];
    let (one, other, room) = (&mut [0; _], &mut [0; _], &mut [0; _]);
    let parts = [Characteristic {
        uuid: Uuid::Long(9),
        properties: Properties::NOTIFY,
        security: Security::Encrypted,
        size: Size::UpTo(20),
        report: Some(ReportReference::Input(1)),
    }];
    let services = [BluetoothService { uuid: Uuid::Short(0xFF00), parts: &parts }];
    let who = AppIdentity {
        name: bluetooth::Name::new("Relógio"),
        address: AppAddress::Numbered(1),
        ..AppIdentity::default()
    };
    let profile = BluetoothProfile { who, service: Uuid::Short(0xFF00), appearance: 0x0540, services: &services };
    let role = BluetoothRole::Profile(&profile);
    let address = Address([0xC1, 2, 3, 4, 5, 6]);
    let (pace, power) = (Pace::between(1000, 1100), Power::up_to_dbm(0));
    let beacon = Beacon::new(address, AddressKind::RandomStatic, pace, power, &[2, 0xFF, 7]).expect("it fits");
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
        Request::Lengthen { name: "a", size: 70_000 },
        Request::MakeFolder { name: "a/b" },
        Request::Shorten { name: "a", size: 70_000 },
        Request::AddFrom { name: "a", from: "b", at: 70_000, most: 8192 },
        Request::Space,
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
        Request::Fact(KitFact::Firmware),
        Request::Fact(KitFact::Version),
        Request::Fact(KitFact::Chip),
        Request::BatteryDetails,
        Request::Modules,
        Request::Stop(Part::Beacon),
        Request::KeepSending(Part::Nfc),
        Request::Log { level: LogLevel::Warning, text: "três" },
        Request::LogLevel,
        Request::Micros,
        Request::OwnKey,
        Request::UseSlot { slot: 12, crypt: Crypt::Encrypt, start: [1; 16], blocks: &[2; 16] },
        Request::UseSlot { slot: 100, crypt: Crypt::Decrypt, start: [1; 16], blocks: &[2; 32] },
    ];
    let bluetooth = [
        OnBluetooth::Be(RoleBytes::new(&role, room).expect("it is small")),
        OnBluetooth::Press(hid::Report::Mouse(hid::Mouse { x: -1, ..Default::default() })),
        OnBluetooth::Send { channel: 1, bytes: b"oi" },
        OnBluetooth::Forget,
        OnBluetooth::Beacon(beacon),
    ];
    let bluetooth = bluetooth.map(|ask| [as_bytes(Request::Bluetooth(Rest::FOLLOWS)), as_bytes(ask)].concat());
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
    let all = requests.map(as_bytes).into_iter().chain(deeds.map(|deed| as_bytes(Request::Tell(deed))));
    all.chain(bluetooth)
        .chain(air::each_request())
        .chain(nfc::each_request())
        .chain(cards::each_request())
        .chain(computer::each_request())
        .chain(crate::wires::tests::each_request())
        .collect()
}

fn each_did() -> Vec<Vec<u8>> {
    let (ends, two) = (Ends::new(&[".txt"]).expect("it is one"), Ends::new(&[".sub", ".nfc"]).expect("two are few"));
    let wish = Wish::new;
    let wishes = [
        Wish { text: "oi", numbers: [1, 64, 0], ..wish(Asks::Text, "Texto") },
        Wish { text: "Casa", ends, at: Some("loja/Casa.txt"), ..wish(Asks::Name, "Nome") },
        Wish { ends, empty: "Nenhum", ..wish(Asks::File, "Abrir") },
        Wish {
            ends: two,
            empty: "Nenhum",
            text: "/ext",
            at: Some("/ext/subghz/Casa.sub"),
            ..wish(Asks::File, "Abrir")
        },
        Wish { numbers: [4, 8, 0], bytes: &[1, 2, 3, 4], ..wish(Asks::Hex, "Chave") },
        Wish { numbers: [-1, 99, 5], text: "x", ..wish(Asks::Number, "Vezes") },
        Wish { text: " oi ", numbers: [1, 255, 0], ..wish(Asks::Exact, "Texto") },
        Wish { numbers: [1, 63, 0], ..wish(Asks::Secret, "Senha") },
        Wish { empty: "Nenhum", text: "/ext", numbers: [1, 32, 0], ..wish(Asks::Files, "Juntar") },
        Wish { numbers: [0, 0, 70_000], ..wish(Asks::Type(Through::Cable), "Digitar") },
        Wish { numbers: [0, 0, 1], ..wish(Asks::Type(Through::Bluetooth), "Digitar") },
        Wish { numbers: [1, 20, 0], ..wish(Asks::Optional, "Fone") },
        Wish { numbers: [2026, 12, 25], ..wish(Asks::Date, "Validade") },
        Wish { numbers: [14, 32, 0], ..wish(Asks::Time, "Hora") },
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
        Signal::DoneQuietly,
        Signal::DoneInLight,
    ];
    let others = [Did::Stay, Did::Progress, Did::Moved, Did::Felt, Did::Keys, Did::Opened, Did::Returned, Did::Closed];
    let opens = [true, false].map(|comes_back| Did::Open { file: "/ext/subghz/Casa.sub", comes_back });
    let all = others.into_iter().chain(signals.map(Did::Says)).chain(wishes.map(Did::Ask));
    all.chain([Did::Refused("Não é uma chave")]).chain(opens).map(as_bytes).collect()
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
    let found =
        [each_event(), each_news(), each_request(), each_did(), screens, vec![card], nfc::each_answer()].map(hash);
    assert_eq!(
        found,
        ["6ed22093", "a99b27b0", "463997e9", "b067d2a2", "7804bf58", "99e49ba7", "8e319559"],
        "what it hears, is told, asks for, did and shows, its card, and what it is answered"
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
    let limits = |kind, least, most| Wish { numbers: [least, most, 0], ..Wish::new(kind, "") };
    let hex = |least, most, bytes| Wish { bytes, ..limits(Asks::Hex, least, most) };
    let number = |least, most| limits(Asks::Number, least, most);
    let secret = |longest| limits(Asks::Secret, 1, longest);
    let several = |most| limits(Asks::Files, 1, most);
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
    let told = card.command.map(|told| (told.word, told.parts().collect::<Vec<_>>()));
    assert_eq!(told, Sample::COMMAND.map(|command| (command.word, command.parts.to_vec())));
    assert!(card.is_led);
    assert_eq!(card.explains.iter().collect::<Vec<_>>(), Sample::EXPLAINS);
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
    // A line of the help that would tell the terminal to do something.
    assert!(Card::read(&with("All of", "\x1B[2J  ")).is_err());

    // An old file may be in the root of the card with a dot in front, and what is the firmware's never is one.
    let old = "apps/Games/sample.save";
    assert!(Card::read(&with(old, ".sample.settings.saved")).is_ok());
    for new in [".mods/apps/allowed.txt", ".modules-of-the-device"] {
        assert!(Card::read(&with(old, new)).is_err(), "{new:?}");
    }
}

/// Looks at all that goes after a request, as the firmware does.
fn open(request: Request<'_>) -> Result<String, Bad> {
    Ok(match request {
        Request::OnAir(ask) => format!("{:?}", ask.open::<OnAir<'_>>()?),
        Request::Nfc(ask) => format!("{:?}", ask.open::<NfcRequest<'_>>()?),
        Request::Rfid(ask) => format!("{:?}", ask.open::<RfidUse<'_>>()?),
        Request::ContactKey(ask) => format!("{:?}", ask.open::<KeyUse<'_>>()?),
        Request::OneWire(ask) => format!("{:?}", ask.open::<WireUse<'_>>()?),
        Request::Wired(ask) => format!("{:?}", ask.open::<Wired<'_>>()?),
        Request::Bluetooth(ask) => format!("{:?}", ask.open::<OnBluetooth<'_>>()?),
        Request::Computer(ask) => format!("{:?}", ask.open::<Computer<'_>>()?),
        request => format!("{request:?}"),
    })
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
        let _ = Reader::new(&message).take::<Request<'_>>().map(open);
        let _ = Card::read(&message);
    });
}
