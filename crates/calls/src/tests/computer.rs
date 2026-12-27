// SPDX-License-Identifier: GPL-3.0-only

//! What an app and a computer have to say to each other.

use std::vec::Vec;

use oxiflipper_kit::{
    Ban, Button, DiskIdentity, Ending, Endpoint, EndpointKind, Led, Mistake, News, Parity, Part, Refusal, Right,
    SerialSettings, SmartCard, Stops, UsbClass, UsbInterface, UsbRole, Way,
    bluetooth::Name,
    ccid::{Atr, Command, Protocols, Status},
    hid::{Buttons, Key, Keyboard, Media, Modifiers, Mouse, Report, Slots, UsbIdentity},
    terminal::{Held, Key as Typed, Pressed},
};

use super::{as_bytes, news_as_bytes};
use crate::{Computer, Request, Rest, UsbRoleBytes};

pub fn each_news() -> Vec<Vec<u8>> {
    let settings = SerialSettings { parity: Parity::Odd, stops: Stops::Two, ..SerialSettings::new(115_200) };
    let request = oxiflipper_kit::Request { kind: 0xA1, request: 1, value: 0x0300, index: 2, length: 64 };
    let asked =
        |expects| News::CardAsked(Command { class: 0, instruction: 0xA4, parameters: [4, 0], data: b"AID", expects });
    let mut news = Vec::from([
        News::Ended(Part::Session, Ending::Refused(Refusal::NotAllowed(Ban::Right(Right::Remote)))),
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
    news.iter().map(news_as_bytes).collect()
}

pub fn each_request() -> Vec<Vec<u8>> {
    let bytes = |ask: Computer<'_>| [as_bytes(Request::Computer(Rest::FOLLOWS)), as_bytes(ask)].concat();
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
    let roles = roles.iter().map(|role| bytes(Computer::Be(UsbRoleBytes::Given(role))));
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
    roles.chain(calls.map(bytes)).collect()
}
