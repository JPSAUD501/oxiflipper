// SPDX-License-Identifier: GPL-3.0-only

use std::{vec, vec::Vec};

use oxiflipper_kit::{
    Lasts, News, Part, Pin, Radio, Tuning,
    infrared::{self, Raw},
    signal::{Carrier, Pulse},
    subghz::{self, Code, Extra, Maker, Pace, Preset, Protocol, Quality, Step, Strength},
};

use super::{as_bytes, news_as_bytes};
use crate::{AirNews, DESK, OnAir, Reader, Request, Rest, Row, Told, Writer, put_air_news, put_news};

pub fn each_request() -> Vec<Vec<u8>> {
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
    let lengths = Row::new(&[9000, 4500, 560]).expect("three are few");
    let pulses = [Pulse::high(350), Pulse::low(Pulse::LONGEST)];
    let pulses = Row::new(&pulses).expect("two are few");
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
    let all = codes.into_iter().chain(presses).chain(others).map(|ask| {
        let bytes = as_bytes(ask);
        assert_eq!(Reader::new(&bytes).take(), Ok(ask));
        [as_bytes(Request::OnAir(Rest::FOLLOWS)), bytes].concat()
    });
    all.collect()
}

pub fn each_news() -> Vec<Vec<u8>> {
    let message = infrared::Message::new(infrared::Protocol::Sirc20, 5, 6).expect("a button");
    let code = Code::new(Protocol::KeeLoq, 64, 5).expect("a code");
    let news = [
        News::Infrared(infrared::Signal::Known(message)),
        News::Pulses(Part::SubGhz, &[Pulse::high(5)]),
        News::Silence(Part::Infrared),
        News::Code(&code, Strength(-512)),
        News::Packet(b"hello", Strength(-900), Quality(12)),
    ];
    news.iter().map(news_as_bytes).chain([raw()]).collect()
}

/// It takes a way of its own to the app.
fn raw() -> Vec<u8> {
    let lengths = [9000, 4500, 0, 127, 128, u32::MAX];
    let raw = Raw::new(Carrier { frequency: 56_000, duty: 500_000 }, &lengths).expect("a signal");
    let news = News::Infrared(infrared::Signal::Raw(raw));
    let mut desk = vec![0; DESK];
    let mut to = Writer::new(&mut desk);
    assert!(put_news(&news, put_air_news, &mut to));
    let length = to.finish().expect("it is short");
    desk.truncate(length);
    let Ok(Told::Air(told)) = Reader::new(&desk).take() else { panic!("it was just written") };
    assert_eq!(told.open().ok(), AirNews::of(news));
    desk
}
