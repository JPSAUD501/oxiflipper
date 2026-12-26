// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::Book;

/// What Momentum asks of the radio stack, one line each.
#[derive(Deserialize)]
struct Asked {
    asked: Vec<String>,
}

#[derive(Deserialize)]
struct Keys {
    loaded: bool,
    encryption: Option<String>,
    identity: Option<String>,
    devices: Option<String>,
    file: Option<String>,
}

#[derive(Deserialize)]
struct File {
    file: String,
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let everything: &[&str] = &[""];
    // The name of the case, the question, and the lines that say something new.
    let profiles = [
        ("serial", "serial 2 dev", everything),
        ("unknown case", "serial 0 dev", &["seen"]),
        ("black case", "serial 1 dev", &["seen"]),
        ("transparent case", "serial 3 dev", &["seen"]),
        ("long branch", "serial 0 a-branch-with-a-long-name", &["value 2A28"]),
        ("remote", "remote \"\"", everything),
        ("remote with a long name", "remote \"Sofa remote with a long name\"", &["public", "name", "seen"]),
    ];
    let mut cases = Vec::new();
    for (name, question, wanted) in profiles {
        cases.extend(asked(oracle, name, &format!("bluetooth profile {question}"), wanted));
    }
    book.write("bluetooth/profile", cases);

    let pairing: &[&str] = &["pairing", "authentication"];
    let mut cases = Vec::new();
    for (method, name) in ["open", "shows a code", "compares codes"].iter().enumerate() {
        for (keeps, bonding) in [("forgets", 0), ("keeps", 1)] {
            let question = format!("bluetooth pairing {method} {bonding}");
            cases.extend(asked(oracle, &format!("{name}, {keeps}"), &question, pairing));
        }
    }
    book.write("bluetooth/pairing", cases);

    let sessions = [
        ("room", "1024 phone:200 read phone:200 phone:200 phone:200 phone:200 phone:24 read phone:1 read"),
        ("too much", "64 phone:60 phone:10 read phone:65 read"),
        ("session", "1024 open session:00 session:00000000 session:01 session:01000000 close"),
        ("messages", "1024 send:1 send:243 send:244 send:486 send:487"),
    ];
    let mut cases = Vec::new();
    for (name, question) in sessions {
        let mut case = Case::new(name);
        case.add("events", question);
        let answer: Asked = oracle.ask(&format!("bluetooth serial {question}")).expect("it only counts");
        answer.asked.iter().for_each(|line| case.add("asked", line));
        cases.push(case);
    }
    book.write("bluetooth/serial", cases);

    let mut cases = Vec::new();
    for (percent, charging) in [(0, 0), (73, 0), (73, 1), (100, 1)] {
        let question = format!("bluetooth battery {percent} {charging}");
        cases.extend(asked(oracle, &format!("{percent} {charging}"), &question, everything));
    }
    book.write("bluetooth/battery", cases);

    // The time at least and at most in milliseconds, the step of the power, and the data.
    let beacons = ["20 20 0 01", "50 150 25 0201060302EDFE", "1000 1150 31 0201060302EDFE", "10240 10240 25 01"];
    let steps = (0..32).map(|step| format!("50 150 {step} 01"));
    let mut cases = Vec::new();
    for beacon in beacons.map(str::to_owned).into_iter().chain(steps) {
        cases.extend(asked(oracle, &beacon, &format!("bluetooth beacon {beacon}"), everything));
    }
    book.write("bluetooth/beacon", cases);

    book.write("bluetooth/keys", keys(oracle));
    book.write("bluetooth/switch", switch(oracle));
}

fn asked(oracle: &mut Oracle, name: &str, question: &str, wanted: &[&str]) -> Option<Case> {
    let answer: Asked = oracle.ask(question).ok()?;
    let mut case = Case::new(name);
    for line in answer.asked.iter().filter(|line| wanted.iter().any(|start| line.starts_with(start))) {
        case.add("asked", line);
    }
    Some(case)
}

/// The header of a file that is no text: its kind, its version and the sum of the rest.
fn saved(kind: u8, version: u8, data: &[u8]) -> Vec<u8> {
    let sum = data.iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    [&[kind, version, sum, 0, 0, 0, 0, 0], data].concat()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Files that Momentum wrote, and files that it reads or refuses.
fn keys(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let devices: Vec<u8> = (0..68).map(|at: u8| at.wrapping_mul(37) ^ 0xA5).collect();
    for (name, devices) in [("made with nobody", &[][..]), ("made with devices", &devices)] {
        let mut case = Case::new(name);
        let answer: File = oracle.ask(&format!("bluetooth keep \"{}\"", hex(devices))).expect("there is room");
        case.add("devices", hex(devices));
        case.add("file", answer.file);
        cases.push(case);
    }

    let keys: Vec<u8> = (0x40..0x60).collect();
    let mut damaged = saved(0x18, 1, &[&keys[..], &devices].concat());
    damaged[20] ^= 1;
    let mut stamped = saved(0x18, 1, &[&keys[..], &devices].concat());
    stamped[3..8].copy_from_slice(&[1, 2, 3, 4, 5]);
    let files = [
        ("read", saved(0x18, 1, &[&keys[..], &devices].concat())),
        ("read with nobody", saved(0x18, 1, &keys)),
        ("read with a date", stamped),
        ("before there were keys", saved(0x18, 0, &devices)),
        ("damaged", damaged),
        ("half of the keys", saved(0x18, 1, &keys[..16])),
        ("newer", saved(0x18, 2, &keys)),
        ("another kind", saved(0x19, 1, &keys)),
        ("only the start", vec![0x18, 1]),
        ("as much as fits", saved(0x18, 1, &[&keys[..], &[0x11; 2028]].concat())),
        ("too much", saved(0x18, 1, &[&keys[..], &[0x11; 2029]].concat())),
    ];
    for (name, file) in files {
        let mut case = Case::new(name);
        case.add("read", hex(&file));
        if let Ok(answer) = oracle.ask::<Keys>(&format!("bluetooth keys {}", hex(&file))) {
            case.add("loaded", answer.loaded);
            for (key, value) in [
                ("encryption", answer.encryption),
                ("identity", answer.identity),
                ("devices", answer.devices),
                ("file", answer.file),
            ] {
                value.into_iter().for_each(|value| case.add(key, value));
            }
        }
        cases.push(case);
    }
    cases
}

fn switch(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, is_on) in [("made off", 0), ("made on", 1)] {
        let mut case = Case::new(name);
        let answer: File = oracle.ask(&format!("bluetooth switch {is_on}")).expect("it is one byte");
        case.add("file", answer.file);
        cases.push(case);
    }
    let files = [
        ("on", saved(0x19, 0, &[1])),
        ("off", saved(0x19, 0, &[0])),
        ("newer", saved(0x19, 1, &[1])),
        ("another kind", saved(0x18, 0, &[1])),
        ("damaged", vec![0x19, 0, 0, 0, 0, 0, 0, 0, 1]),
        ("empty", saved(0x19, 0, &[])),
    ];
    for (name, file) in files {
        let mut case = Case::new(name);
        let answer: Switch = oracle.ask(&format!("bluetooth settings {}", hex(&file))).expect("it is read or not");
        case.add("read", hex(&file));
        case.add("on", answer.on);
        cases.push(case);
    }
    cases
}
