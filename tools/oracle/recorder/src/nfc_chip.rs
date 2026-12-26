// SPDX-License-Identifier: GPL-3.0-only

//! The driver of the NFC chip: every transfer of the SPI, and every pulse that it plays itself.

use oxiflipper_golden::{Case, pack_pulses};
use serde::Deserialize;

use crate::Book;
use oxiflipper_oracle::Oracle;

#[derive(Deserialize)]
struct Told {
    log: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Line(String),
    /// In ticks of a clock of 64 MHz.
    Pulses(Vec<i32>),
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let mut cases = Vec::new();
    let mut run = |name: &str, supply: u8, steps: &str| {
        let Ok(told) = oracle.ask::<Told>(&format!("nfc-chip {supply} {steps}")) else { return };
        let mut case = Case::new(name);
        case.add("supply", supply);
        // How the chip starts is the same each time, and there once.
        let start = told.log.iter().position(|entry| matches!(entry, Entry::Line(line) if line == "do wake"));
        for entry in &told.log[start.unwrap_or_default()..] {
            match entry {
                Entry::Pulses(ticks) => case.add("ticks", pack_pulses(ticks)),
                Entry::Line(line) => match line.split_once(' ') {
                    Some((what, rest)) => case.add(what, rest),
                    None => unreachable!("every line has a first word"),
                },
            }
        }
        cases.push(case);
    };

    // The steps of the chip are 23.4 mV.
    const FIVE: u8 = 200;
    run("start", FIVE, "init");
    run("start on a low battery", 153, "init");
    run("start on 3.6 V", 154, "init");

    let mut read = |name: &str, steps: &str| run(name, FIVE, &format!("init wake {steps}"));
    let long = "5A".repeat(256);
    read("a reader of type A wakes a card", "reader=a field wupa hear=0400");
    read("a reader of type A wakes a new card", "reader=a field reqa hear=0400");
    read("a reader of type A asks for a number", "reader=a field ask-number=9320 hear=DEADBEEF22");
    read("a reader of type A asks", "reader=a field ask=3000 hear=04112233");
    read("a reader of type A hears a few bits", "reader=a field ask=3000 hear=0A/4");
    read("a reader of type A asks a lot", &format!("reader=a field ask={long} hear={long}"));
    read("a reader of type A with a parity of its own", "reader=a field ask-own=C000014702/36 hear=0B1613/18");
    read("a reader of type B asks", "reader=b field ask=050008 hear=5011223344");
    read("a reader of FeliCa asks", "reader=f field ask=0600FFFF0000 hear=1201");
    read("a reader of ISO15693 asks", "reader=v field ask=260100F60A");
    read("a reader of ISO15693 asks 31 bytes", &format!("reader=v field ask={}", "1B".repeat(31)));
    read("a reader of ISO15693 asks 32 bytes", &format!("reader=v field ask={}", "1B".repeat(32)));
    for (name, halves) in [
        ("hears an answer", halves("0001E4", 1)),
        ("hears an answer that ends with the last byte", halves("0001E4", 0)),
        ("hears only the start of one", "17".to_owned()),
        ("hears nothing of sense", "00FF".to_owned()),
        ("hears cards that answer together", "B7FF0F".to_owned()),
    ] {
        read(&format!("a reader of ISO15693 {name}"), &format!("reader=v field ask=2601 hear={halves}"));
    }
    read("a reader goes on with another technology", "reader=a field ask=3000 reset reader=b field ask=050008");
    read("a reader is done", "reader=a field ask=3000 reset rest");

    read("a card of type A with 4 bytes", "card=a be-a=DEADBEEF:0400:08 chosen hear=3000 answer=0102");
    read("a card of type A with 7 bytes", "card=a be-a=04112233445580:4400:20 chosen hear=E080 answer=0578");
    read("a card of type A answers a few bits", "card=a be-a=DEADBEEF:0400:08 chosen hear=3000 answer=0A/4");
    read("a card of type A with a parity of its own", "card=a chosen hear=3000 answer-own=0123456789:15");
    read("a card of type A answers a few bits by itself", "card=a chosen hear=3000 answer-own=0A/4:00");
    read("a card of type A sleeps", "card=a be-a=DEADBEEF:0400:08 chosen hear=5000 sleep");
    read("a card of type A is idle", "card=a be-a=DEADBEEF:0400:08 chosen hear=52/7 idle");
    read("a card of FeliCa", "card=f be-f=12FC01020304050607081112131415161718 hear=1006 answer=0C07");
    let four = |bytes: &[u8]| {
        let pairs = bytes.iter().flat_map(|byte| (0..4).map(move |at| byte >> (at * 2) & 3));
        pairs.map(|pair| format!("{:02X}", 2u8 << (pair * 2))).collect::<String>()
    };
    read("a card of ISO15693", &format!("card=v hear=21{}04 answer=0001E4", four(&[0x26, 0x01, 0x1B])));
    read("a card of ISO15693 answers with a start", "card=v hear=01 start-only");
    for (name, bytes) in [("1 and 1", [1, 1]), ("38 and 1", [0x26, 0x01])] {
        read(
            &format!("a card of ISO15693 hears {name}, one of 256"),
            &format!("card=v hear=81{}04", one_of_256(&bytes)),
        );
    }
    read("a card is done", "card=a be-a=DEADBEEF:0400:08 reset rest");

    read("a field of somebody else", "watch");
    read("a field of somebody else, and done", "watch unwatch");
    book.write("nfc-chip/transfers", cases);
}

/// How the chip hears an answer of ISO15693: two halves for each bit, the first one lowest. The end can have this many
/// bytes of silence after it.
fn halves(bytes: &str, silence: usize) -> String {
    let mut halves = vec![true, true, true, false, true];
    for at in (0..bytes.len()).step_by(2) {
        let byte = u8::from_str_radix(&bytes[at..at + 2], 16).expect("it is hex");
        for bit in (0..8).map(|bit| byte >> bit & 1 != 0) {
            halves.extend([!bit, bit]);
        }
    }
    halves.extend([true, false, true, true, true]);
    let byte = |halves: &[bool]| halves.iter().rev().fold(0, |byte, half| byte << 1 | u8::from(*half));
    halves.chunks(8).map(byte).chain(vec![0; silence]).map(|byte| format!("{byte:02X}")).collect()
}

/// The places in which a reader makes a pause, when there are 256 for each byte.
fn one_of_256(bytes: &[u8]) -> String {
    let mut places = String::new();
    for byte in bytes {
        let place = usize::from(*byte) * 2 + 1;
        for at in 0..64 {
            places += &format!("{:02X}", if place / 8 == at { 1u8 << (place % 8) } else { 0 });
        }
    }
    places
}
