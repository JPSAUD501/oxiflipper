// SPDX-License-Identifier: GPL-3.0-only

use std::{format, string::String, vec, vec::Vec};

use oxiflipper_hash::sha256;
use oxiflipper_kit::{Ban, By, Missing, Right};
use proptest::prelude::*;

use super::*;
use crate::{
    DESK, Request,
    hardware::{ROW, Rest},
    put_answer, read_answer,
};

fn as_bytes<'a>(value: impl Crosses<'a>) -> Vec<u8> {
    let mut desk = [0; DESK];
    let mut to = Writer::new(&mut desk);
    to.put(value);
    let length = to.finish().expect("it is short");
    desk[..length].to_vec()
}

fn open(request: &[u8]) -> Option<Wired<'_>> {
    let Ok(Request::Wired(wired)) = Reader::new(request).take() else { return None };
    wired.open().ok()
}

const PULSES: [Pulse; 3] = [Pulse::high(10), Pulse::low(0), Pulse::high(Pulse::LONGEST)];

fn each_ask(each: &mut dyn FnMut(Wired<'_>)) {
    let shifts = [
        Shift { beats: 32, write: [Some((Pin::A6, u32::MAX)), None], read: Some(Pin::B3) },
        Shift { beats: 1, write: [None, Some((Pin::Sio, 1))], read: None },
    ];
    let spi = SpiSettings::new(8_000_000, SpiMode::Mode3);
    let own = SpiSettings { is_lowest_first: true, bits: 12, select: None, ..spi };
    let old = SerialSettings {
        data: DataBits::Seven,
        parity: Parity::Even,
        stops: Stops::OneAndHalf,
        is_swapped: true,
        turns: Some((Pin::A4, Level::High)),
        ..SerialSettings::new(300)
    };
    let steps = [I2cAsk::Write(&[0x10, 0x20]), I2cAsk::Read(300), I2cAsk::Write(&[])];
    let asks = [
        Wired::Watch { pin: Pin::B2, pull: Pull::Up },
        Wired::Listen { pin: Pin::W1, pull: Pull::Down, silence: 150_000 },
        Wired::Ask { pin: Pin::C3, low: 19_000, silence: 1_000 },
        Wired::Level(Pin::Rx),
        Wired::Millivolts(Pin::C0),
        Wired::Sample { pins: Row::new(&[Pin::A7, Pin::C1]).expect("two are few"), rate: 1_000 },
        Wired::Drive { pin: Pin::A7, how: Drive::OpenDrain(Pull::None), level: Level::High },
        Wired::Set(Pin::A7, Level::Low),
        Wired::Oppose(Pin::A7, Pin::A6),
        Wired::Pulses {
            pin: Pin::A7,
            pulses: Row::new(&PULSES).expect("three are few"),
            lasts: Lasts::Times(300),
            goes_on: true,
        },
        Wired::Bits { pin: Pin::A4, shape: BitShape::LAMPS, bytes: &[1, 2], goes_on: false },
        Wired::Wave { pin: Pin::Tx, frequency: 32_768, duty: 500_000 },
        Wired::Sound(Pin::A4),
        Wired::Shift { clock: Pin::B3, speed: 1_000_000, steps: Row::new(&shifts).expect("two are few") },
        Wired::Release(Pin::Swc),
        Wired::OpenI2c { speed: 400_000 },
        Wired::I2c { address: I2cAddress::Short(0x23), steps: Steps::new(steps.into_iter()).expect("three are few") },
        Wired::I2c { address: I2cAddress::Long(0x3A5), steps: Steps::new([].into_iter()).expect("none are few") },
        Wired::Overhear,
        Wired::OpenSpi(spi),
        Wired::Spi { write: &[0x9F], read: 3, goes_on: true },
        Wired::Transfer { bytes: &[7; ROW], goes_on: false },
        Wired::Follow(own),
        Wired::Reply(b"yes"),
        Wired::OpenSerial(SerialPort::Main, Ways::Both, old),
        Wired::OpenSerial(SerialPort::Second, Ways::Hears, SerialSettings::new(9_600)),
        Wired::OpenSerial(SerialPort::Main, Ways::Talks, SerialSettings::new(4_000_000)),
        Wired::Write(SerialPort::Second, b"AT"),
        Wired::Close(SerialPort::Main),
        Wired::OpenOneWire(Pin::W1),
        Wired::OneWire { write: &[0xCC, 0xBE], read: 9 },
        Wired::Next(None),
        Wired::Next(Some([1, 2, 3, 4, 5, 6, 7, 8])),
        Wired::PowerOn,
        Wired::RestartPower { off: 500 },
        Wired::IsPowerOn,
    ];
    asks.into_iter().for_each(each);
}

fn each_told(each: &mut dyn FnMut(Told<'_>)) {
    let heard = [
        OnBus::Start,
        OnBus::Byte { byte: 0x46, is_taken: true },
        OnBus::Byte { byte: 0, is_taken: false },
        OnBus::Stop,
    ];
    let news = [
        News::Ended(Part::Pins, Ending::Whole),
        News::Ended(Part::Serial, Ending::Stopped),
        News::Ended(Part::Power, Ending::Refused(Refusal::Overloaded)),
        News::Lost(Part::I2c, Refusal::InUse(By::Module)),
        News::Broken(Part::Serial, 1),
        News::Bytes(Part::Serial, 1, b"$GPGGA"),
        News::Pause(1),
        News::Pin(Pin::B2, Level::High, u32::MAX),
        News::PinPulses(Pin::C3, &PULSES),
        News::PinSilence(Pin::C3),
        News::PulsesOver(Pin::A7),
        News::Samples(&[0, 2_500]),
        News::OnBus(&heard),
        News::Sent(Part::Serial, 0),
        News::Flawed(0, Flaw::Parity),
        News::Flawed(0, Flaw::Frame),
        News::Flawed(1, Flaw::Noise),
    ];
    news.into_iter().for_each(|news| each(Told::of(news).expect("it is from the pins")));
}

const REFUSALS: [Refusal; 9] = [
    Refusal::InUse(By::App(Part::Spi)),
    Refusal::InUse(By::Other),
    Refusal::Missing(Missing::Chip),
    Refusal::NotAllowed(Ban::Right(Right::Pins)),
    Refusal::NotAllowed(Ban::Key),
    Refusal::NotAllowed(Ban::Locked),
    Refusal::NotPossible,
    Refusal::Damaged,
    Refusal::Overloaded,
];

/// As with the other messages of [`VERSION`](crate::VERSION) 1, an app that was built years ago writes these bytes.
#[test]
fn what_the_pins_say_crosses_and_stays_as_it_is() {
    let (mut asked, mut heard, mut refused) = (Vec::new(), Vec::new(), Vec::new());
    each_ask(&mut |wired| {
        let bytes = [as_bytes(Request::Wired(Rest::FOLLOWS)), as_bytes(wired)].concat();
        assert_eq!(open(&bytes), Some(wired));
        asked.push(bytes);
    });
    asked.push(as_bytes(Request::Stop(Part::OneWire)));
    each_told(&mut |told| {
        let bytes = as_bytes(told);
        assert_eq!(Reader::new(&bytes).take(), Ok(told));
        heard.push(bytes);
    });
    for refusal in REFUSALS {
        let mut desk = [0; 8];
        let mut to = Writer::new(&mut desk);
        put_answer(&mut to, Err(refusal));
        let length = to.finish().expect("it is short");
        assert_eq!(read_answer(&mut Reader::new(&desk[..length])), Ok(Err(refusal)));
        refused.push(desk[..length].to_vec());
    }
    let hash = |messages: Vec<Vec<u8>>| {
        let messages: Vec<&[u8]> = messages.iter().map(Vec::as_slice).collect();
        sha256(&messages)[..4].iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let found = [asked, heard, refused].map(hash);
    assert_eq!(found, ["6b3674f6", "96d5c73a", "383b1f66"], "what it asks for, hears, and is refused");
}

/// More than one message has room for never gets into one: it would be a mistake of ours, or an app that is none.
#[test]
fn a_row_never_has_more_than_there_is_room_for() {
    let pulses = [Pulse::high(1); Pulse::MOST + 1];
    assert!(Row::new(&pulses).is_none());
    assert!(Told::of(News::PinPulses(Pin::C3, &pulses)).is_none());
    assert!(Told::of(News::Bytes(Part::Serial, 0, &[0; ROW + 1])).is_none());
    let mut bytes = as_bytes(Row::new(&pulses[1..]).expect("so many fit"));
    bytes[..2].copy_from_slice(&(pulses.len() as u16).to_le_bytes());
    bytes.extend([0; 4]);
    assert_eq!(Reader::new(&bytes).take::<Row<'_, Pulse>>(), Err(Bad));
}

#[test]
fn no_bytes_from_an_app_are_more_than_they_say() {
    let mut messages = vec![];
    each_ask(&mut |wired| messages.push(as_bytes(wired)));
    let changes = prop::collection::vec((0_usize..40, any::<u8>()), 0..6);
    proptest!(|(at in any::<prop::sample::Index>(), changes in changes, cut in 0_usize..60)| {
        let mut bytes = at.get(&messages).clone();
        for (at, byte) in changes {
            if let Some(place) = bytes.get_mut(at) {
                *place = byte;
            }
        }
        if cut < 30 {
            bytes.truncate(cut);
        }
        if let Ok(wired) = Reader::new(&bytes).take::<Wired<'_>>() {
            // It is one that an app could have written.
            let again = as_bytes(wired);
            prop_assert_eq!(Reader::new(&again).take(), Ok(wired));
        }
    });
}
