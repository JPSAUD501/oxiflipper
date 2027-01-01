// SPDX-License-Identifier: GPL-3.0-only

use std::vec::Vec;

use oxiflipper_kit::{
    Lasts, News, OnCoil, Part, Pin, Refusal, Trouble, Which, WireTalk,
    ibutton::{Command, Speed},
    rfid::{Demodulation, Waves},
    signal::Pulse,
};

use super::{as_bytes, news_as_bytes};
use crate::{Commands, KeyUse, Piece, Reader, Request, Rest, RfidUse, WireUse};

const PULSES: &[Pulse] = &[Pulse::low(240), Pulse::high(Pulse::LONGEST), Pulse::low(0)];

pub fn each_request() -> Vec<Vec<u8>> {
    let field = Demodulation::Psk.field();
    let waves = [Waves::once(240, 0), Waves { on: u16::MAX, off: 8, times: 64 }].map(Waves::to_bytes).concat();
    let piece = |is_first| Piece { bytes: &waves, is_first, is_last: !is_first };
    let lasts = [Lasts::Once, Lasts::Times(3), Lasts::WhileHeld, Lasts::UntilStopped];
    let work = [
        RfidUse::WatchField,
        RfidUse::Listen(field),
        RfidUse::Send { how: OnCoil::Ask(field), piece: piece(true) },
        RfidUse::Send { how: OnCoil::Bare(Lasts::Times(9)), piece: piece(false) },
    ];
    let loads = lasts.map(|lasts| RfidUse::Send { how: OnCoil::Load(lasts), piece: piece(true) });
    let keys = [
        KeyUse::Listen,
        KeyUse::Talk { how: WireTalk { has_reset: true, ..WireTalk::default() }, write: &[0x33], read: 8 },
        KeyUse::Bit { bit: true, speed: Speed::Overdrive },
        KeyUse::Say(piece(true)),
        KeyUse::Be { number: [7; 8], piece: piece(false) },
        KeyUse::Memory { at: 512, read: 32 },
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
    let work = work.into_iter().chain(loads).map(|work| {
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
    let news = [
        News::Pulses(Part::Rfid, PULSES),
        News::Silence(Part::Rfid),
        News::Served(Part::ContactKey),
        News::Lost(Part::Rfid, Refusal::File(Trouble::Full)),
    ];
    news.iter().map(news_as_bytes).collect()
}
