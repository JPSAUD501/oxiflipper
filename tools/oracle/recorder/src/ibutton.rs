// SPDX-License-Identifier: GPL-3.0-only

//! The contact keys: their files, and Momentum's side of the 1-Wire bus against models of a key and of a reader.

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, merge, words};

const NUMBER: &str = "12 34 56 78 9A BC";
/// What a blank key has, so that a write that does nothing shows.
const NOTHING: &str = "010000000000003D";

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = files(oracle);
    book.write("ibutton/files", cases);
    let cases = keys(oracle);
    book.write("ibutton/keys", cases);
    let cases = blanks(oracle);
    book.write("ibutton/blanks", cases);
    let cases = emulations(oracle);
    book.write("ibutton/emulations", cases);
    let cases = signals(oracle);
    book.write("ibutton/signals", cases);
}

/// The check that ends a ROM, as Maxim gives it.
fn crc(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, byte| (0..8).fold(crc ^ byte, |crc, _| crc >> 1 ^ if crc & 1 == 1 { 0x8C } else { 0 }))
}

fn rom(family: u8, number: &str) -> Vec<u8> {
    let mut rom = vec![family];
    rom.extend(number.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("two digits")));
    rom.push(crc(&rom));
    rom
}

fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02X}").expect("a text takes all");
        text
    })
}

/// Bytes that are all in another place when a page or an address is wrong.
fn memory(size: usize) -> Vec<u8> {
    (0..size).map(|i| u8::try_from((i * 7 + i / 32) % 251).expect("it is below 251")).collect()
}

fn file(protocol: &str, fields: &[(&str, &[u8])]) -> String {
    let mut text = format!("Filetype: Flipper iButton key\nVersion: 2\nProtocol: {protocol}\n");
    for (name, bytes) in fields {
        writeln!(text, "{name}: {}", spaced(bytes)).expect("a text takes all");
    }
    text
}

fn ds1990() -> String {
    file("DS1990", &[("Rom Data", &rom(0x01, NUMBER))])
}

fn ds1992() -> String {
    file("DS1992", &[("Rom Data", &rom(0x08, NUMBER)), ("Sram Data", &memory(128))])
}

fn ds1996() -> String {
    file("DS1996", &[("Rom Data", &rom(0x0C, NUMBER)), ("Sram Data", &memory(8192))])
}

fn ds1971() -> String {
    file("DS1971", &[("Rom Data", &rom(0x14, NUMBER)), ("Eeprom Data", &memory(32))])
}

fn files(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Answer {
        protocol: Option<String>,
        manufacturer: Option<String>,
        valid: Option<bool>,
        has_memory: Option<bool>,
        id_can_be_written: Option<bool>,
        copy_can_be_written: Option<bool>,
        uid: Option<String>,
        brief: Option<String>,
        details: Option<String>,
        error: Option<String>,
        saved: Option<String>,
        after_an_edit: Option<String>,
    }

    let good = rom(0x01, NUMBER);
    let mut wrong_check = good.clone();
    wrong_check[7] ^= 1;
    let old = |kind: &str, data: &str| {
        format!(
            "Filetype: Flipper iButton key\nVersion: 1\n# Key type can be Cyfral, Dallas or Metakom\nKey type: {kind}\n# Data size for Cyfral is 2, for Metakom is 4, for Dallas is 8\nData: {data}\n"
        )
    };
    let cases = [
        ("a DS1990", ds1990()),
        ("a DS1992", ds1992()),
        ("a DS1971", ds1971()),
        ("a DS1420", file("DS1420", &[("Rom Data", &rom(0x81, NUMBER))])),
        ("another key of Dallas", file("(non-specific)", &[("Rom Data", &rom(0x02, NUMBER))])),
        ("a Cyfral", file("Cyfral", &[("Data", &[0x12, 0x34])])),
        ("a Metakom", file("Metakom", &[("Data", &[0x12, 0x34, 0x56, 0x78])])),
        ("the check is wrong", file("DS1990", &[("Rom Data", &wrong_check)])),
        ("the family is of another key", file("DS1990", &[("Rom Data", &rom(0x08, NUMBER))])),
        ("the ROM is short", file("DS1990", &[("Rom Data", &good[..7])])),
        ("the ROM is long", file("DS1990", &[("Rom Data", &[&good[..], &[0xFF]].concat())])),
        ("no ROM", file("DS1990", &[])),
        ("the memory is short", file("DS1992", &[("Rom Data", &rom(0x08, NUMBER)), ("Sram Data", &memory(127))])),
        ("a key that nobody knows", file("DS1999", &[("Rom Data", &good)])),
        ("a file of version 1, Dallas", old("Dallas", &spaced(&good))),
        ("a file of version 1, Cyfral", old("Cyfral", "12 34")),
        ("a file of version 1, Cyfral with eight bytes", old("Cyfral", "12 34 00 00 00 00 00 00")),
        ("a file of version 1, Metakom", old("Metakom", "12 34 56 78")),
        ("a file of version 3", ds1990().replace("Version: 2", "Version: 3")),
        ("a file of something else", ds1990().replace("iButton key", "RFID key")),
    ];
    let mut recorded = Vec::new();
    for (name, text) in cases {
        let Ok(answer) = oracle.ask::<Answer>(&format!("ibutton file {}", quote(text.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        case.add("file", quote(text.as_bytes()));
        let Some(protocol) = answer.protocol else {
            case.add("opens", false);
            recorded.push(case);
            continue;
        };
        case.add("protocol", protocol);
        case.add("manufacturer", answer.manufacturer.expect("every key has one"));
        for (key, value) in [
            ("valid", answer.valid),
            ("has_memory", answer.has_memory),
            ("id_can_be_written", answer.id_can_be_written),
            ("copy_can_be_written", answer.copy_can_be_written),
        ] {
            case.add(key, value.expect("every key says so"));
        }
        for (key, value) in
            [("uid", answer.uid), ("brief", answer.brief), ("details", answer.details), ("error", answer.error)]
        {
            if let Some(value) = value {
                case.add(key, quote(&bytes(&value)));
            }
        }
        case.add("after_an_edit", answer.after_an_edit.expect("every key can be edited"));
        let saved = bytes(&answer.saved.expect("every key can be saved"));
        if saved == text.as_bytes() {
            case.add("saved", "the same");
        } else {
            case.add("saved", quote(&saved));
        }
        recorded.push(case);
    }
    recorded
}

/// Momentum's reader with every key that it knows.
fn keys(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Answer {
        found: bool,
        protocol: Option<String>,
        valid: Option<bool>,
        saved: Option<String>,
    }

    let mut wrong_check = rom(0x01, NUMBER);
    wrong_check[7] ^= 1;
    let mut cases = Vec::new();
    for (name, kind, rom, memory) in [
        ("a DS1990", "ds1990", rom(0x01, NUMBER), vec![]),
        ("a DS1420", "ds1990", rom(0x81, NUMBER), vec![]),
        ("another key of Dallas", "ds1990", rom(0x02, NUMBER), vec![]),
        ("a DS1992", "ds1992", rom(0x08, NUMBER), memory(128)),
        ("a DS1996", "ds1996", rom(0x0C, NUMBER), memory(8192)),
        ("a DS1971", "ds1971", rom(0x14, NUMBER), memory(32)),
        ("the check is wrong", "ds1990", wrong_check, vec![]),
        ("the ROM is all zeros", "ds1990", vec![0; 8], vec![]),
    ] {
        let mut question = format!("ibutton read {kind} {}", hex(&rom));
        if !memory.is_empty() {
            write!(question, " {}", hex(&memory)).expect("a text takes all");
        }
        let Ok(answer) = oracle.ask::<Answer>(&question) else { continue };
        let mut case = Case::new(name);
        case.add("rom", hex(&rom));
        case.add("found", answer.found);
        if answer.found {
            case.add("protocol", answer.protocol.expect("a key that was found has one"));
            case.add("valid", answer.valid.expect("a key that was found says so"));
            let saved = answer.saved.expect("a key that was found can be saved");
            assert!(saved.contains(&spaced(&rom)), "{name}: another ROM in {saved}");
            if !memory.is_empty() {
                case.add("memory_is_the_same", saved.contains(&spaced(&memory)));
            }
        }
        cases.push(case);
    }
    cases
}

/// What each blank key has after Momentum wrote it.
fn blanks(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Blank {
        rom: String,
        memory: Option<String>,
    }

    #[derive(Deserialize)]
    struct Answer {
        written: bool,
        blank: Blank,
    }

    let number = ["rw1990.1", "rw1990.2", "tm01", "tm2004", "ds1990"].map(|kind| (kind, "id", ds1990(), NOTHING));
    let copies = [
        ("ds1992", "copy", ds1992(), "0800000000000067"),
        ("ds1996", "copy", ds1996(), "0C00000000000000"),
        ("ds1971", "copy", ds1971(), "1400000000000000"),
        // The number of a key with a memory also goes to a key without one.
        ("tm2004", "id", ds1992(), NOTHING),
        ("rw1990.1", "id", ds1992(), NOTHING),
        // The person puts the wrong key.
        ("ds1971", "copy", ds1992(), "1400000000000000"),
        ("ds1990", "copy", ds1992(), NOTHING),
    ];
    let mut cases = Vec::new();
    for (kind, what, text, before) in number.into_iter().chain(copies) {
        let question = format!("ibutton write {what} {} {kind} {before}", quote(text.as_bytes()));
        let Ok(answer) = oracle.ask::<Answer>(&question) else { continue };
        let protocol = text.lines().nth(2).and_then(|line| line.strip_prefix("Protocol: ")).expect("we wrote it there");
        let mut case = Case::new(format!("the {what} of a {protocol} to a {kind}"));
        case.add("written", answer.written);
        case.add("rom", &answer.blank.rom);
        if let Some(memory) = &answer.blank.memory {
            let wanted = text.lines().nth(4).and_then(|line| line.split_once(": ")).expect("it has a memory").1;
            case.add("memory_is_the_same", *memory == wanted.replace(' ', ""));
        }
        cases.push(case);
    }
    cases
}

/// What a reader hears from Momentum's key.
fn emulations(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Answer {
        reader: Vec<String>,
    }

    let search = |family| format!("search {}", hex(&rom(family, NUMBER)));
    let other_number = format!("search {}", hex(&rom(0x01, "12 34 56 78 9A BD")));
    let match_rom = |family| format!("write 55{}", hex(&rom(family, NUMBER)));
    let cases = [
        ("the number of a DS1990", ds1990(), "reset write 33 read 8 reset write 33 read 8".to_owned()),
        ("the other command for the number", ds1990(), "reset write 0F read 8".to_owned()),
        ("a DS1990 is searched for", ds1990(), format!("reset {}", search(0x01))),
        ("another key is searched for", ds1990(), format!("reset {other_number}")),
        ("a command that a DS1990 does not know", ds1990(), "reset write CC read 1 reset write 33 read 1".to_owned()),
        ("a reader that stops halfway", ds1990(), "reset write 33 read 3 reset write 33 read 8".to_owned()),
        ("two pages of a DS1992", ds1992(), "reset write CC write F01000 read 64".to_owned()),
        (
            "the number of a DS1992, and then its memory",
            ds1992(),
            "reset write 33 read 8 write F07800 read 8".to_owned(),
        ),
        ("past the end of a DS1992", ds1992(), "reset write CC write F07E00 read 4".to_owned()),
        ("a DS1992 that is called by its number", ds1992(), format!("reset {} write F00000 read 4", match_rom(0x08))),
        ("a DS1992 that is searched for", ds1992(), format!("reset {} write F00000 read 4", search(0x08))),
        (
            "a DS1992 that is written",
            ds1992(),
            "reset write CC write 0F0000AABB reset write CC write AA read 5".to_owned(),
        ),
        ("the memory of a DS1971", ds1971(), "reset write CC write F000 read 32".to_owned()),
        ("a DS1996", ds1996(), "reset write CC write F0E01F read 32".to_owned()),
        (
            "a DS1996 in overdrive",
            ds1996(),
            "reset write 3C fast write F0E01F read 32 slow reset write 33 read 8".to_owned(),
        ),
    ];
    let mut recorded = Vec::new();
    for (name, text, talk) in cases {
        let question = format!("ibutton emulate {} {talk}", quote(text.as_bytes()));
        let Ok(answer) = oracle.ask::<Answer>(&question) else { continue };
        let protocol = text.lines().nth(2).and_then(|line| line.strip_prefix("Protocol: ")).expect("we wrote it there");
        let mut case = Case::new(name);
        case.add("key", protocol);
        case.add("reader_does", talk);
        for heard in answer.reader {
            case.add("reader_hears", heard);
        }
        recorded.push(case);
    }
    recorded
}

/// Cyfral and Metakom send by themselves for as long as they have power. In microseconds.
fn signals(oracle: &mut Oracle) -> Vec<Case> {
    const CYCLES: i32 = 64;

    #[derive(Deserialize)]
    struct Sent {
        cycles: Vec<i32>,
    }

    #[derive(Deserialize)]
    struct Key {
        protocol: String,
        data: String,
        after: usize,
    }

    #[derive(Deserialize)]
    struct Heard {
        keys: Vec<Key>,
    }

    let mut cases = Vec::new();
    for (protocol, data, pulses) in [
        ("Cyfral", vec![0x12, 0x34], 2 * 9 * 4),
        ("Cyfral", vec![0x00, 0x00], 2 * 9 * 4),
        ("Cyfral", vec![0xFF, 0xFF], 2 * 9 * 4),
        ("Metakom", vec![0x12, 0x35, 0x56, 0x78], 2 * 36 + 2),
        // The parity of the second byte is wrong. Momentum sends such a key, and does not hear it.
        ("Metakom", vec![0x12, 0x34, 0x56, 0x78], 2 * 36 + 2),
        ("Metakom", vec![0x00, 0x00, 0x00, 0x00], 2 * 36 + 2),
        ("Metakom", vec![0xFF, 0xFF, 0xFF, 0xFF], 2 * 36 + 2),
    ] {
        let text = file(protocol, &[("Data", &data)]);
        let Ok(sent) = oracle.ask::<Sent>(&format!("ibutton encode {} {}", quote(text.as_bytes()), pulses * 5)) else {
            continue;
        };
        let sent = merge(sent.cycles);
        let name = format!("{protocol} {}", hex(&data));
        let mut case = Case::new(&name);
        case.add(
            "sent",
            words(
                &sent[..pulses]
                    .iter()
                    .map(|cycles| (cycles + cycles.signum() * CYCLES / 2) / CYCLES)
                    .collect::<Vec<_>>(),
            ),
        );
        cases.push(case);

        let from =
            |start: usize, percent: i32| sent[start..].iter().map(|cycles| cycles * percent / 100).collect::<Vec<_>>();
        let mut damaged = from(0, 100);
        damaged[pulses / 2] /= 4;
        for (how, signal) in [
            ("as it is sent", from(0, 100)),
            ("from the middle", from(pulses / 2 + 1, 100)),
            ("10% slower", from(0, 110)),
            ("10% faster", from(0, 90)),
            ("40% slower", from(0, 140)),
            ("40% faster", from(0, 60)),
            ("one pulse is cut short", damaged),
            ("upside down", from(0, -100)),
        ] {
            // The other numbers say nothing new about time.
            if !matches!(data[..], [0x12, 0x34] | [0x12, 0x35, ..]) && how != "as it is sent" {
                continue;
            }
            let Ok(heard) = oracle.ask::<Heard>(&format!("ibutton decode {}", words(&signal))) else { continue };
            let mut case = Case::new(format!("{name}, {how}"));
            match heard.keys.first() {
                None => case.add("heard", "nothing"),
                Some(key) => {
                    case.add("heard", format!("{} {}", key.protocol, key.data));
                    case.add("after_pulses", key.after);
                }
            }
            cases.push(case);
        }
    }
    cases
}
