// SPDX-License-Identifier: GPL-3.0-only

//! What an app and a computer have to say to each other.

use std::{format, string::String, vec::Vec};

use oxiflipper_kit::{
    Ban, Button, DiskIdentity, Ending, Endpoint, EndpointKind, Led, Missing, Mistake, News, NoHardware, Parity, Part,
    Refusal, Right, SerialSettings, SmartCard, UsbClass, UsbInterface, UsbRole, Way,
    bluetooth::Name,
    ccid::{Atr, Command, Protocols, Status},
    hid::{Buttons, Key, Keyboard, Lamps, Media, Modifiers, Mouse, Report, Slots, UsbIdentity},
    terminal::{Held, Key as Typed, Pressed},
};
use proptest::prelude::*;

use super::{as_bytes, sha256};
use crate::{Computer, REQUEST, Reader, Request, Role, Writer, serve};

fn each_news() -> Vec<News<'static>> {
    let settings = SerialSettings { parity: Parity::Odd, has_two_stops: true, ..SerialSettings::new(115_200) };
    let request = oxiflipper_kit::Request { kind: 0xA1, request: 1, value: 0x0300, index: 2, length: 64 };
    let asked =
        |expects| News::CardAsked(Command { class: 0, instruction: 0xA4, parameters: [4, 0], data: b"AID", expects });
    let mut news = Vec::from([
        News::Ended(Part::Usb, Ending::Stopped),
        News::Ended(Part::Session, Ending::Refused(Refusal::NotAllowed(Ban::Right(Right::Remote)))),
        News::Lost(Part::SubGhz, Refusal::Missing(Missing::Radio)),
        News::Progress(Part::Nfc, 40),
        News::Connected(Part::Usb, true),
        News::Lamps(Lamps { caps_lock: true, ..Lamps::default() }),
        News::Bytes(Part::Serial, 1, "olá".as_bytes()),
        News::Broken(Part::Serial, 1),
        News::Port { channel: 1, settings, is_open: true, is_asking: false },
        News::Disk { read: 1 << 40, written: 512 },
        News::Request(request, b"dados"),
        News::Command("lista 5"),
        News::Interrupted,
        News::Typed('ã'),
        News::Asleep(Part::Usb, true),
        News::Room(Part::Terminal, 0),
        News::CardOn,
        asked(None),
        asked(Some(65_536)),
        News::Led(Led::Open("/ext/infrared/TV.ir")),
        News::Led(Led::Press(Button::Named("Power"))),
        News::Led(Led::Release),
        News::Led(Led::Tap(Button::At(70_000))),
        News::Led(Led::Bytes(&[1, 2])),
        News::Waiting,
    ]);
    let keys = [Typed::Letter('ç'), Typed::Enter, Typed::PageDown, Typed::Function(12), Typed::Unknown];
    news.extend(keys.map(|key| News::Key(Pressed { key, held: Held::CTRL })));
    news
}

/// Every call that has to do with a computer.
fn each_call(each: &mut dyn FnMut(Computer<'_>)) {
    let identity = UsbIdentity { vendor: 0x0483, product: 0x5740, ..UsbIdentity::default() };
    let endpoints = [
        Endpoint::new(1, Way::ToComputer, EndpointKind::Interrupt { every: 8 }),
        Endpoint { extra: &[5], ..Endpoint::new(1, Way::FromComputer, EndpointKind::Bulk) },
    ];
    let own = UsbInterface { is_for_winusb: true, name: Name::new("Fio"), ..UsbInterface::new([0xFF; 3], &[9], &[]) };
    let interfaces = [
        UsbInterface { report: &[5, 1], ..UsbInterface::new([3, 0, 0], &[], &endpoints[..1]) },
        UsbInterface { endpoints: &endpoints[1..], ..own },
    ];
    let hello = Atr::new(Protocols::Both, b"oxi").expect("it is short");
    let disk = DiskIdentity { usb: UsbIdentity::default(), revision: Name::new("1.0"), ..DiskIdentity::default() };
    let roles = [
        UsbRole::Controls(None),
        UsbRole::Controls(Some(identity)),
        UsbRole::Serial,
        UsbRole::TwoSerials,
        UsbRole::Disk { file: "/ext/disco.img", is_read_only: true, identity: &disk },
        UsbRole::Class(&UsbClass::new(identity, &interfaces)),
        UsbRole::SmartCard(&SmartCard { reader: Some(identity), hello }),
    ];
    roles.iter().for_each(|role| each(Computer::Be(Role::Given(role))));
    let (mut keyboard, mut media) =
        (Keyboard { modifiers: Modifiers::LEFT_CTRL, ..Keyboard::default() }, Slots::default());
    // The first place is free again, and the second key stays in its own.
    let _ = (keyboard.keys.press(Key::A), keyboard.keys.press(Key::F12), keyboard.keys.release(Key::A));
    media.press(Media::MUTE);
    let calls = [
        Computer::Press(Report::Keyboard(keyboard)),
        Computer::Press(Report::Mouse(Mouse { buttons: Buttons::MIDDLE, x: -5, y: 127, wheel: -128 })),
        Computer::Press(Report::Media(media)),
        Computer::Send { channel: 1, bytes: b"ola" },
        Computer::Answer(None),
        Computer::Answer(Some(&[])),
        Computer::PutCard(true),
        Computer::AnswerCard { answer: b"Ana", status: Status::DONE },
        Computer::OpenTerminal("contas"),
        Computer::Print("5 4"),
        Computer::TakeKeys,
        Computer::Done,
        Computer::OpenSession,
        Computer::Feed(&[0, 0xFF]),
        Computer::Take { most: 512 },
        Computer::AnswerLeader(None),
        Computer::AnswerLeader(Some(Mistake { code: 70_000, text: "sem botão" })),
        Computer::SendLeader(b"oi"),
    ];
    calls.into_iter().for_each(each);
}

fn calls() -> Vec<Vec<u8>> {
    let mut all = Vec::from([as_bytes(Request::Stop(Part::Terminal))]);
    each_call(&mut |call| all.push([as_bytes(Request::Computer), as_bytes(call)].concat()));
    all
}

#[test]
fn news_of_a_computer_cross_as_they_are() {
    for news in each_news() {
        assert_eq!(Reader::new(&as_bytes(news)).take(), Ok(news));
    }
}

/// An app that was built years ago writes these bytes, and reads them. See `what_version_1_says_stays_as_it_is`.
#[test]
fn what_version_1_says_to_a_computer_stays_as_it_is() {
    let hash = |messages: Vec<Vec<u8>>| {
        let messages: Vec<&[u8]> = messages.iter().map(Vec::as_slice).collect();
        sha256(&messages)[..4].iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let news = each_news().into_iter().map(as_bytes).collect();
    assert_eq!([news, calls()].map(hash), ["3d4dce7f", "e2e5c030"], "what it hears, and what it asks for");
}

/// Whatever an app says that it is to the computer, it is a whole description or none.
#[test]
fn no_bytes_of_an_app_stop_what_has_the_cable() {
    let messages = calls();
    let place = prop_oneof![(0_usize..60), (0_usize..REQUEST)];
    let changes = prop::collection::vec((place, prop_oneof![any::<u8>(), Just(0), Just(0xFF)]), 0..5);
    let strategy = (any::<prop::sample::Index>(), changes, 0..REQUEST);
    proptest!(ProptestConfig::with_cases(10_000), |((message, changes, cut) in strategy)| {
        let mut message = message.get(&messages).clone();
        for (at, byte) in changes {
            if let Some(place) = message.get_mut(at) {
                *place = byte;
            }
        }
        message.truncate(if cut % 4 == 0 { cut } else { REQUEST });
        let _ = serve(&message, &mut NoHardware, &mut Writer::new(&mut [0; REQUEST]));
    });
}
