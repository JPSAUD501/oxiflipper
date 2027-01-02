// SPDX-License-Identifier: GPL-3.0-only

//! A second core that says yes to everything, and tells what it was asked in the words of the recordings of Momentum.

use std::collections::HashMap;

use oxiflipper_second_core::{Host, News, Packet};

/// Where the numbers of ST's core begin. It has two services of its own before ours.
const FIRST_PLACE: u16 = 0x000C;
const DEVICE: [u16; 3] = [5, 6, 8];
pub const LINK: u16 = 0x0801;

#[derive(Default)]
pub struct Radio {
    pub asked: Vec<String>,
    /// The number of each characteristic, by its place.
    names: HashMap<u16, String>,
    next_place: u16,
    /// The status of the next answers to a command, before it says yes again.
    pub refuses: HashMap<u16, Vec<u8>>,
}

struct Words<'a>(&'a [u8]);

impl<'a> Words<'a> {
    fn some(&mut self, count: usize) -> &'a [u8] {
        let (some, rest) = self.0.split_at(count);
        self.0 = rest;
        some
    }

    fn byte(&mut self) -> u8 {
        self.some(1)[0]
    }

    fn word(&mut self) -> u16 {
        u16::from_le_bytes(self.some(2).try_into().expect("two bytes"))
    }

    fn counted(&mut self) -> &'a [u8] {
        let count = self.byte();
        self.some(count.into())
    }

    fn uuid(&mut self) -> String {
        match self.byte() {
            1 => format!("{:04X}", self.word()),
            2 => {
                let digits: String = self.some(16).iter().rev().map(|byte| format!("{byte:02x}")).collect();
                [&digits[..8], &digits[8..12], &digits[12..16], &digits[16..20], &digits[20..]].join("-")
            }
            kind => panic!("a number of kind {kind}"),
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

impl Radio {
    fn take_places(&mut self, count: u16) -> u16 {
        let place = FIRST_PLACE + self.next_place;
        self.next_place += count;
        place
    }

    /// The place of a characteristic, by its number.
    pub fn place(&self, uuid: &str) -> u16 {
        *self.names.iter().find(|(_, name)| *name == uuid).expect("the device has it").0
    }

    /// The answer, as a packet.
    fn answer(&mut self, packet: &[u8]) -> Vec<u8> {
        let (command, mut words) = (u16::from_le_bytes([packet[0], packet[1]]), Words(&packet[3..]));
        assert_eq!(usize::from(packet[2]), words.0.len(), "the length of {command:04X}");
        let mut rest = Vec::new();
        let line = match command {
            0xFC0C => {
                let what = match words.byte() {
                    0x00 => "public address",
                    0x2E => "random address",
                    0x18 => "identity key",
                    0x08 => "encryption key",
                    place => panic!("a setting at {place}"),
                };
                format!("{what} {}", hex(words.counted()))
            }
            0xFC0F => {
                let is_high = words.byte();
                format!("power {:02X}, high {is_high}", words.byte())
            }
            0xFD01 => return done(command, &[]),
            0xFC8A => {
                assert_eq!((words.byte(), words.byte()), (1, 0), "a device that others connect to");
                words.byte();
                return done(command, &DEVICE.map(u16::to_le_bytes).concat());
            }
            0xFD06 => {
                let (_, place, offset) = (words.word(), words.word(), words.byte());
                assert_eq!(offset, 0);
                let value = words.counted();
                match self.names.get(&place) {
                    _ if place == DEVICE[1] => format!("name {}", str::from_utf8(value).expect("a text")),
                    _ if place == DEVICE[2] => format!("appearance {}", hex(value)),
                    name => format!("value {}, {}", name.expect("one that was added"), hex(value)),
                }
            }
            0x2031 => format!("speeds: all {}, send {}, receive {}", words.byte(), words.byte(), words.byte()),
            0xFC85 => {
                format!("pairing with display {}", if words.byte() == 0 { "only" } else { "and yes or no" })
            }
            0xFC86 => {
                let [bonding, mitm, secure, keypress, least, most, fixed] = words.some(7) else { panic!() };
                assert_eq!(words.some(4), [0; 4], "no code that is always the same");
                let fixed = if *fixed == 0 { "allowed" } else { "forbidden" };
                format!(
                    "authentication: bonding {bonding}, mitm {mitm}, secure connections {secure}, keypress {keypress}, \
                     key {least} to {most}, fixed pin {fixed}, identity {}",
                    words.byte()
                )
            }
            0xFC92 => return done(command, &[]),
            0xFD02 => {
                let uuid = words.uuid();
                assert_eq!(words.byte(), 1, "a primary service");
                rest.extend(self.take_places(1).to_le_bytes());
                format!("service {uuid}, places {}", words.byte())
            }
            0xFD04 => {
                words.word();
                let uuid = words.uuid();
                let length = words.word();
                let [properties, permissions, events, key, varies] = words.some(5) else { panic!() };
                let size = if *varies == 0 { "always" } else { "up to" };
                let place = self.take_places(4);
                // The reports of a keyboard have the same number.
                self.names.insert(place, uuid.clone());
                rest.extend(place.to_le_bytes());
                format!(
                    "characteristic {uuid}, {size} {length}, properties {properties:02X}, permissions \
                     {permissions:02X}, events {events:02X}, key {key}"
                )
            }
            0xFD05 => {
                words.word();
                words.word();
                let uuid = words.uuid();
                let most = words.byte();
                let value = words.counted();
                assert_eq!(usize::from(most), value.len());
                rest.extend(self.take_places(1).to_le_bytes());
                format!("descriptor {uuid}, value {}, permissions {:02X}, access {:02X}", hex(value), words.byte(), {
                    words.byte()
                })
            }
            0xFD2C => {
                let _everybody = words.word();
                let _service = words.word();
                let name = &self.names[&words.word()];
                let kind = match words.byte() {
                    0 => "",
                    1 => ", then it is told",
                    _ => ", then an indication",
                };
                let (length, offset) = (words.word(), words.word());
                let line = format!("value {name}, {} bytes at {offset} of {length}{kind}", words.counted().len());
                line
            }
            0xFC83 => {
                assert_eq!(words.byte(), 0);
                let (least, most) = (words.word(), words.word());
                assert_eq!(words.some(2), [0, 0]);
                let name = words.counted().get(1..).unwrap_or_default();
                let services = hex(words.counted());
                format!(
                    "seen every {least} to {most}, services {services}, name {}",
                    str::from_utf8(name).expect("text")
                )
            }
            0x2009 => {
                let answer = words.counted();
                assert_eq!((usize::from(answer[0]), answer[1]), (answer.len() - 1, 0x09), "a whole name");
                format!("answers with the name {}", str::from_utf8(&answer[2..]).expect("text"))
            }
            0xFC81 => "not seen".to_owned(),
            0xFCB0 => {
                let (least, most, channels, kind) = (words.word(), words.word(), words.byte(), words.byte());
                let address = hex(words.some(6));
                format!(
                    "beacon every {least} to {most}, channels {channels}, address {address} of type {kind}, power {:02X}",
                    words.byte()
                )
            }
            0xFCB2 => format!("beacon says {}", hex(words.counted())),
            other => format!("{other:04X} {}", hex(words.some(words.0.len()))),
        };
        self.asked.push(line);
        if let Some(status) = self.refuses.get_mut(&command).and_then(Vec::pop) {
            return answer(command, status, &[]);
        }
        done(command, &rest)
    }

    /// Lets the host say all that it has to say. The news that it makes of the answers come back.
    pub fn talk(&mut self, host: &mut Host, now: u32) -> Vec<String> {
        let mut news = Vec::new();
        let mut packet = Packet::EMPTY;
        while host.next(now, &mut packet) {
            let answer = self.answer(packet.as_bytes());
            news.extend(host.heard(&answer, now).map(|news| format!("{news:?}")));
        }
        news
    }

    /// Something happens, and the host says what it has to say about it.
    pub fn tell<'e>(&mut self, host: &mut Host, event: &'e [u8], now: u32) -> Option<News<'e>> {
        let news = host.heard(event, now);
        self.talk(host, now);
        news
    }
}

/// The number of the next command, for who answers it by hand.
pub fn next(host: &mut Host, now: u32) -> Option<u16> {
    let mut packet = Packet::EMPTY;
    host.next(now, &mut packet).then(|| packet.number())
}

pub fn answer(command: u16, status: u8, rest: &[u8]) -> Vec<u8> {
    let [low, high] = command.to_le_bytes();
    [&[0x0E, rest.len() as u8 + 4, 1, low, high, status][..], rest].concat()
}

fn done(command: u16, rest: &[u8]) -> Vec<u8> {
    answer(command, 0, rest)
}

/// An event of ST's own about the link, which it names first.
pub fn of_st(kind: u16, rest: &[u8]) -> Vec<u8> {
    [&[0xFF, rest.len() as u8 + 4][..], &kind.to_le_bytes(), &LINK.to_le_bytes(), rest].concat()
}

/// Something that says no more than that it came.
pub fn bare_of_st(kind: u16) -> Vec<u8> {
    [&[0xFF, 2][..], &kind.to_le_bytes()].concat()
}

pub fn connected(interval: u16) -> Vec<u8> {
    let start = [0x3E, 19, 0x01, 0];
    let peer = [1, 0, 1, 2, 3, 4, 5, 6];
    [&start[..], &LINK.to_le_bytes(), &peer, &interval.to_le_bytes(), &[0, 0, 0xF4, 0x01, 0]].concat()
}

pub fn pace_changed(interval: u16) -> Vec<u8> {
    [&[0x3E, 10, 0x03, 0][..], &LINK.to_le_bytes(), &interval.to_le_bytes(), &[0, 0, 0xF4, 0x01]].concat()
}

pub fn disconnected() -> Vec<u8> {
    [&[0x05, 4, 0][..], &LINK.to_le_bytes(), &[0x13]].concat()
}

pub fn paired(status: u8) -> Vec<u8> {
    of_st(0x0401, &[status, 0])
}

pub fn written(place: u16, bytes: &[u8]) -> Vec<u8> {
    written_at(place, 0, false, bytes)
}

/// A piece of what was written.
pub fn written_at(place: u16, offset: u16, goes_on: bool, bytes: &[u8]) -> Vec<u8> {
    let offset = offset | u16::from(goes_on) << 15;
    let length = bytes.len() as u16;
    of_st(0x0C01, &[&(place + 1).to_le_bytes()[..], &offset.to_le_bytes(), &length.to_le_bytes(), bytes].concat())
}
