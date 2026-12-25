// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;
use std::fmt;

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, files_in, read, words};

const HELD_SIRC: &str = "SIRC20 0x1FFF 0x7F, held";
const TESTS: &str = "applications/debug/unit_tests/resources/unit_tests/infrared";
const REMOTES: &str = "applications/main/infrared/resources/infrared/assets";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Message {
    protocol: String,
    address: u32,
    command: u32,
    repeat: bool,
}

#[derive(Deserialize)]
struct Heard {
    messages: Vec<Message>,
}

#[derive(Deserialize)]
struct Encoded {
    frames: Vec<Vec<i32>>,
}

#[derive(Deserialize)]
struct Protocol {
    protocol: String,
    address_bits: u32,
    command_bits: u32,
    frequency: u32,
    duty_cycle: f32,
    frames: u32,
}

#[derive(Deserialize)]
struct Protocols {
    protocols: Vec<Protocol>,
}

#[derive(Deserialize)]
struct Remote {
    #[serde(default)]
    signals: Vec<Signal>,
    error: Option<u32>,
    saved: Option<String>,
}

#[derive(Deserialize)]
struct Signal {
    name: String,
    message: Option<Message>,
    frequency: Option<u32>,
    /// None for one that is not a number.
    duty_cycle: Option<f32>,
    pulses: Option<Vec<i32>>,
}

impl Protocol {
    /// The address and the command with all bits set.
    fn largest(&self) -> (u32, u32) {
        ((1 << self.address_bits) - 1, (1 << self.command_bits) - 1)
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { protocol, address, command, repeat } = self;
        write!(f, "{protocol} 0x{address:X} 0x{command:X}{}", if *repeat { " repeat" } else { "" })
    }
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let protocols: Protocols = oracle.ask("infrared protocols").expect("the table has no troubles");
    let mut table = Vec::new();
    for protocol in &protocols.protocols {
        let mut case = Case::new(&protocol.protocol);
        case.add("address_bits", protocol.address_bits);
        case.add("command_bits", protocol.command_bits);
        case.add("frequency", protocol.frequency);
        case.add("duty_cycle", protocol.duty_cycle);
        case.add("frames", protocol.frames);
        table.push(case);
    }
    book.write("infrared/protocols", table);

    let remotes = remotes(oracle);
    book.write("infrared/encode", encode(oracle, &protocols.protocols, &remotes));
    book.write("infrared/decode", decode(oracle, &protocols.protocols, &remotes));
    book.write("infrared/files", files(oracle));
}

/// The signals of the universal remotes, with the name of the file and of the button.
fn remotes(oracle: &mut Oracle) -> Vec<(String, Signal)> {
    let mut signals = Vec::new();
    for path in files_in(&oracle.momentum(REMOTES)) {
        let file = path.file_stem().expect("a file has a name").to_string_lossy().into_owned();
        let remote: Remote = oracle.ask(&format!("infrared file @{}", path.display())).expect("a good file");
        assert_eq!(remote.error, None, "{file}");
        signals.extend(remote.signals.into_iter().enumerate().map(|(i, signal)| {
            let name = format!("{file} {i} {}", signal.name);
            (name, signal)
        }));
    }
    signals
}

fn frames(oracle: &mut Oracle, protocol: &str, address: u32, command: u32, count: u32, presses: u32) -> Vec<Vec<i32>> {
    let encoded: Encoded = oracle
        .ask(&format!("infrared encode {protocol} {address} {command} {count} {presses}"))
        .expect("an encoder has no troubles");
    encoded.frames
}

/// Values that move every bit, and some that real remotes send.
fn values(protocol: &Protocol, remotes: &[(String, Signal)]) -> Vec<(u32, u32)> {
    const REAL: usize = 10;
    let (address, command) = protocol.largest();
    let mut values = vec![
        (0, 0),
        (address, command),
        (0, command),
        (address, 0),
        (0x5555_5555 & address, 0xAAAA_AAAA & command),
        (0xAAAA_AAAA & address, 0x5555_5555 & command),
        (0x1234_5678 & address, 0x8765_4321 & command),
    ];
    let real: BTreeSet<(u32, u32)> = remotes
        .iter()
        .filter_map(|(_, signal)| signal.message.as_ref())
        .filter(|message| message.protocol == protocol.protocol)
        .map(|message| (message.address, message.command))
        .collect();
    values.extend(real.iter().step_by((real.len() / REAL).max(1)));
    let mut seen = BTreeSet::new();
    values.retain(|value| seen.insert(*value));
    values
}

fn encode(oracle: &mut Oracle, protocols: &[Protocol], remotes: &[(String, Signal)]) -> Vec<Case> {
    let mut cases = Vec::new();
    for protocol in protocols {
        for (address, command) in values(protocol, remotes) {
            let message = Message { protocol: protocol.protocol.clone(), address, command, repeat: false };
            let sent = frames(oracle, &protocol.protocol, address, command, 4, 1);
            let next_press = frames(oracle, &protocol.protocol, address, command, 1, 2);

            let mut case = Case::new(message.to_string());
            case.add("frame", pack_pulses(&sent[0]));
            // The silence before a frame fills what the one before left of its time, so the second and the third can
            // differ. From there on they are the same.
            assert_eq!(sent[2], sent[3], "{message}");
            if sent[1] != sent[0] || sent[2] != sent[0] {
                case.add("held", pack_pulses(&sent[1]));
                case.add("held", pack_pulses(&sent[2]));
            }
            if next_press[0] != sent[0] {
                case.add("next_press", pack_pulses(&next_press[0]));
            }
            // What Momentum hears when it listens to itself is not always what it sent.
            let heard = hear(oracle, &sent[0]);
            if heard != Some(vec![message.clone()]) {
                oracle.note(format!("sent {message}, heard {}", list(heard.as_deref().unwrap_or(&[]))));
                for other in heard.iter().flatten() {
                    case.add("heard", other);
                }
                if heard == Some(Vec::new()) {
                    case.add("heard", "nothing");
                }
            }
            cases.push(case);
        }
    }
    cases
}

/// `None` when the answer is not to be trusted.
fn hear(oracle: &mut Oracle, pulses: &[i32]) -> Option<Vec<Message>> {
    oracle.ask(&format!("infrared decode {}", words(pulses))).ok().map(|heard: Heard| heard.messages)
}

fn list(messages: &[Message]) -> String {
    messages.iter().map(Message::to_string).collect::<Vec<_>>().join(", ")
}

fn decode(oracle: &mut Oracle, protocols: &[Protocol], remotes: &[(String, Signal)]) -> Vec<Case> {
    let mut signals: Vec<(String, Vec<i32>)> = Vec::new();

    for path in files_in(&oracle.momentum(TESTS)) {
        let test = Test::read(&read(&path));
        let file = path.file_stem().expect("a file has a name").to_string_lossy().into_owned();
        for (name, pulses, expected) in test.decoder_inputs() {
            // Momentum's own expectation judges the oracle: a difference here means that the shim is wrong, or the test.
            let heard = hear(oracle, &pulses).unwrap_or_default();
            // Its test does the same, because a signal of SIRC says nothing of repeats.
            let same = heard.len() == expected.len()
                && heard.iter().zip(&expected).all(|(heard, expected)| {
                    let repeat = expected.repeat && !expected.protocol.starts_with("SIRC");
                    *heard == Message { repeat, ..expected.clone() }
                });
            if !same {
                oracle.note(format!("{file} {name} expects {}, heard {}", list(&expected), list(&heard)));
            }
            signals.push((format!("{file} {name}"), pulses));
        }
    }

    // How far from perfect a signal can be. A receiver makes the marks longer and the spaces shorter, or the reverse.
    let mut all = Vec::new();
    for protocol in protocols {
        let (address, command) = protocol.largest();
        let frame = &frames(oracle, &protocol.protocol, 0x12 & address, 0x35 & command, 1, 1)[0];
        all.extend_from_slice(frame);
        for percent in [70, 80, 85, 90, 95, 105, 110, 115, 120, 130] {
            let pulses = frame.iter().map(|pulse| pulse * percent / 100).collect();
            signals.push((format!("{} at {percent} percent", protocol.protocol), pulses));
        }
        for skew in [-300, -200, -150, -100, -50, 50, 100, 150, 200, 300] {
            // Both levels move the same way, because a space is negative.
            let pulses: Vec<i32> = frame.iter().map(|pulse| pulse + skew).collect();
            if pulses.iter().zip(frame).all(|(now, before)| now.signum() == before.signum()) {
                signals.push((format!("{} with marks {skew:+}", protocol.protocol), pulses));
            }
        }
    }
    signals.push(("every protocol, one after the other".to_owned(), all));
    // The longest code of SIRC leaves only 6 ms before it comes again.
    let held = frames(oracle, "SIRC20", 0x1FFF, 0x7F, 3, 1).concat();
    signals.push((HELD_SIRC.to_owned(), held));

    // Of the raw signals, all that decode to something, and some that do not.
    const UNKNOWN: usize = 40;
    let raw: Vec<_> = remotes.iter().filter_map(|(name, signal)| Some((name, signal.pulses.as_ref()?))).collect();
    let step = raw.len() / UNKNOWN;
    for (i, (name, pulses)) in raw.into_iter().enumerate() {
        if i % step == 0 && pulses.len() < 150 || hear(oracle, pulses).is_some_and(|heard| !heard.is_empty()) {
            signals.push((name.clone(), pulses.clone()));
        }
    }

    let mut cases = Vec::new();
    for (name, pulses) in signals {
        let Some(messages) = hear(oracle, &pulses) else { continue };
        let mut case = Case::new(name);
        case.add("pulses", pack_pulses(&pulses));
        for message in &messages {
            case.add("message", message);
        }
        cases.push(case);
    }
    cases
}

/// One of Momentum's `.irtest` files: blocks that start with a name.
struct Test {
    blocks: Vec<(String, Vec<(String, String)>)>,
}

impl Test {
    fn read(text: &str) -> Self {
        let mut blocks: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for (key, value) in text.lines().filter_map(|line| line.split_once(": ")) {
            match (key, blocks.last_mut()) {
                ("name", _) => blocks.push((value.to_owned(), Vec::new())),
                (_, Some((_, fields))) => fields.push((key.to_owned(), value.trim().to_owned())),
                (_, None) => {}
            }
        }
        Self { blocks }
    }

    fn block(&self, name: &str) -> &[(String, String)] {
        &self.blocks.iter().find(|(other, _)| other == name).expect("each input has what is expected").1
    }

    fn decoder_inputs(&self) -> Vec<(String, Vec<i32>, Vec<Message>)> {
        let mut inputs = Vec::new();
        for (name, fields) in &self.blocks {
            let Some(number) = name.strip_prefix("decoder_input") else { continue };
            let data = &fields.iter().find(|(key, _)| key == "data").expect("an input has data").1;
            // It starts with the silence before the signal.
            let pulses = data
                .split_whitespace()
                .map(|word| word.parse::<i32>().expect("a duration is a number"))
                .enumerate()
                .map(|(i, duration)| if i % 2 == 0 { -duration } else { duration })
                .collect();
            let expected = self.block(&format!("decoder_expected{number}"));
            inputs.push((name.clone(), pulses, messages(expected)));
        }
        inputs
    }
}

fn messages(fields: &[(String, String)]) -> Vec<Message> {
    let number = |text: &str| {
        text.split_whitespace().rev().fold(0, |all, byte| all << 8 | u32::from_str_radix(byte, 16).expect("a hex byte"))
    };
    let mut messages: Vec<Message> = Vec::new();
    for (key, value) in fields {
        match (key.as_str(), messages.last_mut()) {
            ("protocol", _) => {
                messages.push(Message { protocol: value.clone(), address: 0, command: 0, repeat: false });
            }
            ("address", Some(message)) => message.address = number(value),
            ("command", Some(message)) => message.command = number(value),
            ("repeat", Some(message)) => message.repeat = value == "true",
            _ => {}
        }
    }
    messages
}

fn files(oracle: &mut Oracle) -> Vec<Case> {
    const HEADER: &str = "Filetype: IR signals file\nVersion: 1\n";
    let parsed = |protocol: &str, address: &str, command: &str| {
        format!("#\nname: A\ntype: parsed\nprotocol: {protocol}\naddress: {address}\ncommand: {command}\n")
    };
    let raw = |frequency: &str, duty_cycle: &str, data: &str| {
        format!("#\nname: A\ntype: raw\nfrequency: {frequency}\nduty_cycle: {duty_cycle}\ndata: {data}\n")
    };
    let good = parsed("NEC", "04 00 00 00", "08 00 00 00");
    let after = "#\nname: B\ntype: parsed\nprotocol: RC5\naddress: 01 00 00 00\ncommand: 02 00 00 00\n";
    let many = |count: usize| vec!["500"; count].join(" ");

    let texts = [
        ("empty file", String::new()),
        ("only a header", HEADER.to_owned()),
        ("one parsed signal", HEADER.to_owned() + &good),
        ("one raw signal", HEADER.to_owned() + &raw("38000", "0.330000", "100 200 300")),
        ("a library", "Filetype: IR library file\nVersion: 1\n".to_owned() + &good),
        ("windows line ends", (HEADER.to_owned() + &good + after).replace('\n', "\r\n")),
        ("no line end after the last value", (HEADER.to_owned() + &good).trim_end().to_owned()),
        ("no comments between signals", HEADER.to_owned() + &(good.clone() + after).replace("#\n", "")),
        ("a key that nobody knows", HEADER.to_owned() + &good.replace("type:", "color: red\ntype:") + after),
        ("a name with spaces and accents", HEADER.to_owned() + &good.replace("name: A", "name:  Liga \u{e7}\u{e3}o ")),
        ("a name that is empty", HEADER.to_owned() + &good.replace("name: A", "name: ") + after),
        ("a type that nobody knows", HEADER.to_owned() + &good.replace("parsed", "learned") + after),
        ("a protocol that nobody knows", HEADER.to_owned() + &parsed("NEC99", "04 00 00 00", "08 00 00 00") + after),
        ("a protocol in lower case", HEADER.to_owned() + &parsed("nec", "04 00 00 00", "08 00 00 00") + after),
        ("an address too large for NEC", HEADER.to_owned() + &parsed("NEC", "04 01 00 00", "08 00 00 00") + after),
        ("a command too large for RC5", HEADER.to_owned() + &parsed("RC5", "04 00 00 00", "40 00 00 00") + after),
        ("an address of three bytes", HEADER.to_owned() + &parsed("NEC", "04 00 00", "08 00 00 00") + after),
        ("an address of five bytes", HEADER.to_owned() + &parsed("NEC", "04 00 00 00 00", "08 00 00 00") + after),
        ("no command", HEADER.to_owned() + &good.replace("command: 08 00 00 00\n", "") + after),
        ("the fields in another order", {
            let swapped = "#\nname: A\ntype: parsed\nprotocol: NEC\ncommand: 08 00 00 00\naddress: 04 00 00 00\n";
            HEADER.to_owned() + swapped
        }),
        ("a frequency too low", HEADER.to_owned() + &raw("9999", "0.330000", "100 200 300")),
        ("a frequency too high", HEADER.to_owned() + &raw("1000001", "0.330000", "100 200 300")),
        ("a duty cycle of zero", HEADER.to_owned() + &raw("38000", "0", "100 200 300")),
        ("a duty cycle above one", HEADER.to_owned() + &raw("38000", "33", "100 200 300")),
        ("a duty cycle that is not a number", HEADER.to_owned() + &raw("38000", "x", "100 200 300") + after),
        ("a duty cycle that is nan", HEADER.to_owned() + &raw("38000", "nan", "100 200 300") + after),
        ("commas between the timings", HEADER.to_owned() + &raw("38000", "0.330000", "9000, 4500, 560, 560") + after),
        ("a timing of zero", HEADER.to_owned() + &raw("38000", "0.330000", "100 0 300")),
        ("a negative timing", HEADER.to_owned() + &raw("38000", "0.330000", "100 -200 300") + after),
        ("a timing larger than 32 bits", HEADER.to_owned() + &raw("38000", "0.330000", "100 4294967296 300") + after),
        ("no timings", HEADER.to_owned() + &raw("38000", "0.330000", "") + after),
        ("as many timings as fit", HEADER.to_owned() + &raw("38000", "0.330000", &many(1024))),
        ("one timing too many", HEADER.to_owned() + &raw("38000", "0.330000", &many(1025)) + after),
        ("a raw signal and then a parsed one", HEADER.to_owned() + &raw("56000", "0.500000", "100 200 300") + after),
    ];

    let mut cases = Vec::new();
    for (name, text) in texts {
        let mut case = Case::new(name);
        case.add("file", quote(text.as_bytes()));
        let Ok(remote) = oracle.ask::<Remote>(&format!("infrared file {}", quote(text.as_bytes()))) else { continue };
        for signal in remote.signals {
            let name = quote(&bytes(&signal.name));
            if let Some(message) = signal.message {
                // Upstream leaves `repeat` as it finds it in memory when it reads a file.
                case.add("parsed", format!("{name} {}", Message { repeat: false, ..message }));
            } else if let (Some(frequency), Some(pulses)) = (signal.frequency, signal.pulses) {
                let duty_cycle = signal.duty_cycle.unwrap_or(f32::NAN);
                case.add("raw", format!("{name} {frequency} {duty_cycle}"));
                case.add("pulses", pack_pulses(&pulses));
            }
        }
        if let Some(error) = remote.error {
            case.add("error", what_failed(error));
        }
        match remote.saved {
            None => case.add("error", "header"),
            Some(saved) => case.add("saved", quote(&bytes(&saved))),
        }
        cases.push(case);
    }
    cases
}

/// The names of infrared_error_code.h, in short.
fn what_failed(error: u32) -> &'static str {
    match error & 0xFFFF_FF00 {
        0x8000_0300 => "type is unknown",
        0x8000_0500 => "type",
        0x8000_0700 => "frequency",
        0x8000_0800 => "duty_cycle",
        0x8000_0900 => "count of data",
        0x8000_0A00 => "too much data",
        0x8000_0B00 => "data",
        0x8000_0F00 => "protocol",
        0x8000_1000 => "address",
        0x8000_1100 => "command",
        0x8000_1200 => "invalid message",
        other => panic!("no name for the error 0x{other:X}"),
    }
}
