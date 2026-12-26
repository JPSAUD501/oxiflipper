// SPDX-License-Identifier: GPL-3.0-only

use std::{vec, vec::Vec};

use oxiflipper_kit::{
    ContactKey, KeyRole, Lasts, News, Part, Pin, Refusal, Trouble, Try, Which, WireTalk,
    ibutton::{Command, Speed},
    rfid::{
        Card, Demodulation, Protocol,
        t5577::{Block, Page},
    },
    signal::Pulse,
};

use super::{as_bytes, news_as_bytes};
use crate::{Commands, KeyUse, Reader, Request, Rest, RfidUse, Row, WireUse};

const PULSES: &[Pulse] = &[Pulse::low(240), Pulse::high(Pulse::LONGEST), Pulse::low(0)];

fn tag() -> Card {
    Card::new(Protocol::HidProx, &vec![0xA5; Protocol::HidProx.size()]).expect("it has all of its bytes")
}

pub fn each_request() -> Vec<Vec<u8>> {
    let (tag, field, pulses) = (tag(), Demodulation::Psk.field(), Row::new(PULSES).expect("three are few"));
    let block = |page, at| Block { page, at, data: 0x1234_5678 };
    let blocks = [block(Page::First, 3), block(Page::Second, 1)];
    let words = Card::new(Protocol::Em4100, &[1; 5]).and_then(|card| card.em4305()).expect("it has one");
    let lasts = [Lasts::Once, Lasts::Times(3), Lasts::WhileHeld, Lasts::UntilStopped];
    let work = [
        RfidUse::Read,
        RfidUse::Be(tag),
        RfidUse::Write(tag),
        RfidUse::WriteT5577 { image: tag.t5577().expect("it has one"), old: None, new: Some(7) },
        RfidUse::WatchField,
        RfidUse::HoldField(125_000),
        RfidUse::ReadOnly(Demodulation::Ask),
        RfidUse::ReadOnly(Demodulation::Psk),
        RfidUse::Record { file: "a.psk.raw", field },
        RfidUse::Play { file: "a.psk.raw", lasts: Lasts::UntilStopped },
        RfidUse::Listen(field),
        RfidUse::Ask { field, pulses, goes_on: false },
        RfidUse::BePulses { pulses, lasts: Lasts::Times(9), goes_on: true },
        RfidUse::WriteEm4305(words),
        RfidUse::WriteBlocks { blocks: Row::new(&blocks).expect("two are few"), password: Some(7) },
        RfidUse::LockBlock { block: blocks[0], password: None },
    ];
    let trains = lasts.map(|lasts| RfidUse::SendPulses { pulses, lasts, goes_on: false });
    let keys = [
        KeyUse::Read,
        KeyUse::Save("a.ibtn"),
        KeyUse::Be(KeyRole::Key(ContactKey::Dallas([7; 8]))),
        KeyUse::Be(KeyRole::Key(ContactKey::Cyfral(1))),
        KeyUse::Be(KeyRole::Key(ContactKey::Metakom(2))),
        KeyUse::Write(KeyRole::File("a.ibtn")),
    ];
    let commands = [
        Command { code: 0xBE, takes: 0, says: &[0x50, 5], is_addressed: false },
        Command { code: 0xF0, takes: 2, says: &[7; 32], is_addressed: true },
    ];
    let commands = Commands::new(&commands).expect("two are few");
    let talk = |speed, pause| WireTalk { speed, has_reset: pause == 0, pause };
    let wires = [
        WireUse::Open(Pin::W1),
        WireUse::Talk { how: talk(Speed::Regular, 0), write: &[0xCC, 0xBE], read: 9 },
        WireUse::Talk { how: talk(Speed::Overdrive, 100_000), write: &[], read: 512 },
        WireUse::Bit { bit: true, speed: Speed::Tm01x },
        WireUse::Next { which: Which::All, after: None },
        WireUse::Next { which: Which::Family(0x28), after: Some([1; 8]) },
        WireUse::Next { which: Which::Alarmed, after: None },
        WireUse::Be { pin: Pin::W1, number: [9; 8], knows_overdrive: true, commands },
        WireUse::Answer { code: 0xBE, says: &[1, 2] },
    ];
    let work = work.into_iter().chain(trains).map(|work| {
        let bytes = as_bytes(work);
        assert_eq!(Reader::new(&bytes).take(), Ok(work));
        [as_bytes(Request::Rfid(Rest::FOLLOWS)), bytes].concat()
    });
    let keys = keys.map(|key| {
        let bytes = as_bytes(key);
        assert_eq!(Reader::new(&bytes).take(), Ok(key));
        [as_bytes(Request::ContactKey(Rest::FOLLOWS)), bytes].concat()
    });
    let wires = wires.map(|wire| {
        let bytes = as_bytes(wire);
        assert_eq!(Reader::new(&bytes).take(), Ok(wire));
        [as_bytes(Request::OneWire(Rest::FOLLOWS)), bytes].concat()
    });
    work.chain(keys).chain(wires).collect()
}

pub fn each_news() -> Vec<Vec<u8>> {
    let tag = tag();
    let news = [
        News::Tag(&tag),
        News::ContactKey(ContactKey::Dallas([1, 2, 3, 4, 5, 6, 7, 8])),
        News::ContactKey(ContactKey::Cyfral(0x1234)),
        News::ContactKey(ContactKey::Metakom(0x1234_5678)),
        News::Pulses(Part::Rfid, PULSES),
        News::Silence(Part::Rfid),
        News::Served(Part::ContactKey),
        News::Lost(Part::Rfid, Refusal::File(Trouble::Full)),
    ];
    let tries = [Try::Nothing, Try::Other, Try::Refused, Try::Part, Try::Slow];
    news.into_iter().chain(tries.map(|how| News::Tried(Part::Rfid, how))).map(|news| news_as_bytes(&news)).collect()
}
