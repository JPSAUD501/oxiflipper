// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes};

/// Made up for this, with OpenSSL. Its private key is in the two files, as it is and closed with the made-up key that the
/// oracle has in the slot of the factory.
const CERTIFICATE: &[u8] = include_bytes!("u2f/cert.der");
const KEY_AS_IT_IS: &str = include_str!("u2f/cert_key_open.u2f");
const KEY_OF_THE_FACTORY: &str = include_str!("u2f/cert_key_factory.u2f");

/// Files and a handle that our own code made, for Momentum to go on with. `protocols/u2f/tests/momentum.rs` makes them
/// again and compares.
const OURS: Files = Files {
    certificate_key: Some(include_str!("u2f/ours/cert_key.u2f")),
    key: Some(include_str!("u2f/ours/key.u2f")),
    counter: Some(include_str!("u2f/ours/cnt.u2f")),
};
const OUR_HANDLE: &str = include_str!("u2f/ours/handle.hex");

const SITE: [u8; 32] = [0xAA; 32];
const OTHER_SITE: [u8; 32] = [0xBB; 32];
const CHALLENGE: [u8; 32] = [0xCC; 32];

const PROGRAM: u32 = 1;
const OTHER_PROGRAM: u32 = 2;
const EVERYONE: u32 = u32::MAX;

const PING: u8 = 0x81;
const MESSAGE: u8 = 0x83;
const LOCK: u8 = 0x84;
const INIT: u8 = 0x86;
const WINK: u8 = 0x88;

const ONLY_CHECK: u8 = 7;
const ASK: u8 = 3;
const DO_NOT_ASK: u8 = 8;

#[derive(Deserialize)]
struct Described {
    device: String,
    configuration: String,
    report_map: String,
    manufacturer: String,
    product_name: String,
}

#[derive(Deserialize)]
struct Seen {
    ready: bool,
    packets: Vec<(u32, String)>,
    events: Vec<(u32, String)>,
    certificate_key: Option<String>,
    key: Option<String>,
    counter: Option<String>,
}

#[derive(Clone, Copy)]
struct Files<'a> {
    certificate_key: Option<&'a str>,
    key: Option<&'a str>,
    counter: Option<&'a str>,
}

/// What programs send and a person does, each at a time of its own.
#[derive(Default)]
struct Talk {
    events: Vec<(u32, Event)>,
    now: u32,
}

enum Event {
    Packet(String),
    Ok,
}

impl Talk {
    fn packet(mut self, packet: &[u8]) -> Self {
        self.now += 1;
        let mut packet = packet;
        while let [rest @ .., 0] = packet {
            packet = rest;
        }
        self.events.push((self.now, Event::Packet(hex(packet))));
        self
    }

    fn send(mut self, channel: u32, command: u8, data: &[u8]) -> Self {
        for packet in packets(channel, command, data) {
            self = self.packet(&packet);
        }
        self
    }

    fn ask(self, message: &[u8]) -> Self {
        self.send(PROGRAM, MESSAGE, message)
    }

    fn ok(mut self) -> Self {
        self.now += 1;
        self.events.push((self.now, Event::Ok));
        self
    }

    /// As a program does it: it asks again until the person agrees.
    fn agreed(self, message: &[u8]) -> Self {
        self.ask(message).ok().ask(message)
    }

    fn wait(mut self, milliseconds: u32) -> Self {
        self.now += milliseconds;
        self
    }
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let described: Described = oracle.ask("u2f describe").expect("it has no troubles");
    let mut case = Case::new("usb");
    case.add("device", described.device);
    case.add("configuration", described.configuration);
    case.add("report_map", described.report_map);
    case.add("manufacturer", quote(&bytes(&described.manufacturer)));
    case.add("product_name", quote(&bytes(&described.product_name)));
    book.write("u2f/describe", vec![case]);

    let mut cases = Vec::new();
    let mut talk = |name: &str, files: Files, talk: Talk| -> Seen {
        let (case, seen) = play(oracle, name, files, &talk);
        cases.push(case);
        seen
    };

    let nothing = Files { certificate_key: Some(KEY_AS_IT_IS), key: None, counter: None };
    let register = register(&SITE);
    let first = talk("a first start and a new key", nothing, Talk::default().agreed(&register));
    let handle = handle(&first);
    let texts = [&first.certificate_key, &first.key, &first.counter].map(|text| text.clone().expect("it is made"));
    let [certificate_key, key, counter] = &texts;
    let files = Files { certificate_key: Some(certificate_key), key: Some(key), counter: Some(counter) };
    let login = |consent| sign_in(consent, &SITE, &handle);

    let signed = talk(
        "signing in",
        files,
        Talk::default().ask(&login(ONLY_CHECK)).agreed(&login(ASK)).agreed(&login(ASK)).ask(&login(DO_NOT_ASK)),
    );
    let counted = signed.counter.expect("it is saved");
    talk(
        "a counter of version 1",
        Files { counter: Some(&counted.replace("Version: 2", "Version: 1")), ..files },
        Talk::default().agreed(&login(ASK)),
    );
    talk("a lost counter", Files { counter: None, ..files }, Talk::default().agreed(&login(ASK)));
    talk(
        "a certificate of the factory",
        Files { certificate_key: Some(KEY_OF_THE_FACTORY), ..files },
        Talk::default().agreed(&register),
    );
    talk("a damaged key", Files { key: Some(&key[..100]), ..files }, Talk::default().agreed(&login(ASK)));
    talk("no certificate", Files { certificate_key: None, ..files }, Talk::default().agreed(&login(ASK)));
    talk(
        "files that Oxiflipper made",
        OURS,
        Talk::default().agreed(&sign_in(ASK, &SITE, &from_hex(OUR_HANDLE.trim()))).agreed(&register),
    );

    let mut changed = handle.clone();
    changed[40] ^= 1;
    let foreign = [ONLY_CHECK, ASK, DO_NOT_ASK].map(|consent| sign_in(consent, &SITE, &changed));
    let elsewhere = sign_in(ASK, &OTHER_SITE, &handle);
    talk(
        "a key of someone else",
        files,
        foreign.iter().fold(Talk::default(), |talk, message| talk.ask(message)).agreed(&elsewhere),
    );
    talk("a consent that nobody knows", files, Talk::default().ask(&login(0)));
    talk(
        "a touch for another site",
        files,
        Talk::default().ask(&register).ok().ask(&self::register(&OTHER_SITE)).ask(&register),
    );
    talk("a touch and then a check", files, Talk::default().ask(&register).ok().ask(&login(ONLY_CHECK)).ask(&register));

    talk(
        "messages",
        files,
        [
            &[0, 3, 0, 0][..],
            &[0, 3, 0, 0, 0],
            &[0, 3, 0, 0, 0, 0, 0],
            &[0, 3, 0, 0, 0, 0, 1, 0],
            &[0, 0x40, 0, 0, 0, 0, 0],
            &[1, 3, 0, 0, 0, 0, 0],
            &register[..40],
            &[0, 1, 0, 0, 0, 0, 0],
        ]
        .into_iter()
        .fold(Talk::default(), Talk::ask),
    );

    let long: Vec<u8> = (0..150u8).collect();
    let parts = packets(PROGRAM, PING, &long);
    let others = packets(OTHER_PROGRAM, PING, &long);
    let nonce = [1, 2, 3, 4, 5, 6, 7, 8];
    talk(
        "packets",
        files,
        Talk::default()
            .send(EVERYONE, INIT, &nonce)
            .send(PROGRAM, INIT, &nonce)
            .send(EVERYONE, INIT, &nonce[..7])
            .send(0, PING, b"zero")
            .send(PROGRAM, PING, &[])
            .send(PROGRAM, PING, &long)
            .send(PROGRAM, WINK, &[])
            .send(PROGRAM, WINK, &[1])
            .send(PROGRAM, 0xBC, &[]),
    );
    talk(
        "packets out of order",
        files,
        Talk::default().packet(&parts[0]).packet(&parts[2]).packet(&parts[1]).packet(&parts[2]),
    );
    talk(
        "a message in the middle of another",
        files,
        Talk::default()
            .packet(&parts[0])
            .packet(&others[0])
            .packet(&parts[1])
            .packet(&others[1])
            .packet(&parts[2])
            .packet(&others[2]),
    );
    talk("a message that is cut", files, Talk::default().packet(&parts[0]).wait(3000).packet(&parts[1]));
    talk(
        "a lock",
        files,
        Talk::default()
            .send(PROGRAM, LOCK, &[1])
            .send(OTHER_PROGRAM, PING, b"hello")
            .send(OTHER_PROGRAM, MESSAGE, &[0, 3, 0, 0, 0, 0, 0])
            .send(EVERYONE, INIT, &nonce)
            .send(PROGRAM, MESSAGE, &[0, 3, 0, 0, 0, 0, 0])
            .wait(2000)
            .send(EVERYONE, INIT, &nonce)
            .send(EVERYONE, INIT, &nonce)
            .send(PROGRAM, LOCK, &[0])
            .send(PROGRAM, LOCK, &[11])
            .send(PROGRAM, LOCK, &[]),
    );
    book.write("u2f/talks", cases);
}

fn play(oracle: &mut Oracle, name: &str, files: Files, talk: &Talk) -> (Case, Seen) {
    let before = [("certificate_key", files.certificate_key), ("key", files.key), ("counter", files.counter)];
    let mut question = format!("u2f talk {}", quote(CERTIFICATE));
    for (_, text) in before {
        write!(question, " {}", quote(text.unwrap_or_default().as_bytes())).expect("a text takes all");
    }
    for (at, event) in &talk.events {
        let event = match event {
            Event::Packet(packet) => packet,
            Event::Ok => "ok",
        };
        write!(question, " {at}:{event}").expect("a text takes all");
    }
    let mut seen: Seen = oracle.ask(&question).expect("it has no troubles");
    for text in [&mut seen.certificate_key, &mut seen.key, &mut seen.counter].into_iter().flatten() {
        forget_the_rest(text);
    }

    let mut case = Case::new(name);
    case.add("certificate", hex(CERTIFICATE));
    for (key, text) in before {
        if let Some(text) = text {
            case.add(key, quote(text.as_bytes()));
        }
    }
    if !seen.ready {
        case.add("ready", "false");
    }
    for (at, event) in &talk.events {
        match event {
            Event::Packet(packet) => case.add("in", format!("{at} {packet}")),
            Event::Ok => case.add("agrees", at),
        }
        for (_, event) in seen.events.iter().filter(|(then, _)| then == at) {
            case.add("shown", event);
        }
        for (_, packet) in seen.packets.iter().filter(|(then, _)| then == at) {
            case.add("out", packet.trim_end_matches("00"));
        }
    }
    let after = [
        ("certificate_key_after", files.certificate_key, &seen.certificate_key),
        ("key_after", files.key, &seen.key),
        ("counter_after", files.counter, &seen.counter),
    ];
    for (key, before, after) in after {
        let after = after.as_deref().map(bytes);
        if let Some(after) = after.filter(|after| Some(after.as_slice()) != before.map(str::as_bytes)) {
            case.add(key, quote(&after));
        }
    }
    (case, seen)
}

/// Momentum writes 48 bytes and has set only 32 of them. The others are what was on the stack, which is not the same in
/// each build, and nobody looks at them.
fn forget_the_rest(text: &mut String) {
    let Some(at) = text.find("Data: ") else { return };
    let rest = at + "Data: ".len() + 32 * 3;
    if text.len() > rest {
        text.truncate(rest);
        text.push_str(&["00"; 16].join(" "));
        text.push('\n');
    }
}

/// What the site keeps of a registration, which is the last thing that was answered.
fn handle(seen: &Seen) -> Vec<u8> {
    let mut answer = Vec::new();
    for (_, packet) in &seen.packets {
        let packet = from_hex(packet);
        if packet[4] & 0x80 != 0 {
            answer = packet[7..].to_vec();
        } else {
            answer.extend_from_slice(&packet[5..]);
        }
    }
    assert_eq!((answer[0], answer[66]), (5, 64), "it is a registration");
    answer[67..67 + 64].to_vec()
}

fn register(site: &[u8; 32]) -> Vec<u8> {
    [&[0, 1, ASK, 0, 0, 0, 64], &CHALLENGE[..], site, &[0, 0]].concat()
}

fn sign_in(consent: u8, site: &[u8; 32], handle: &[u8]) -> Vec<u8> {
    let length = u8::try_from(handle.len()).expect("a handle is short");
    [&[0, 2, consent, 0, 0, 0, 65 + length], &CHALLENGE[..], site, &[length], handle, &[0, 0]].concat()
}

fn packets(channel: u32, command: u8, data: &[u8]) -> Vec<[u8; 64]> {
    let (first, rest) = data.split_at(data.len().min(57));
    let length = u16::try_from(data.len()).expect("a message is short").to_be_bytes();
    let start = [&[command], &length[..], first].concat();
    let rest = rest.chunks(59).enumerate().map(|(place, data)| [&[place as u8], data].concat());
    [start]
        .into_iter()
        .chain(rest)
        .map(|data| {
            let mut packet = [0; 64];
            packet[..4].copy_from_slice(&channel.to_be_bytes());
            packet[4..4 + data.len()].copy_from_slice(&data);
            packet
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().as_chunks::<2>().0;
    let byte = |pair: &[u8; 2]| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok();
    digits.iter().map(|pair| byte(pair).unwrap_or_else(|| panic!("{text} is not hex"))).collect()
}
