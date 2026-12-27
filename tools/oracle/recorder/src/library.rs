// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::chance::{Chance, how_many};
use crate::{Book, words};

#[derive(Deserialize)]
struct Sum {
    sum: u16,
}

#[derive(Deserialize)]
struct Sent {
    pulses: Vec<i32>,
}

#[derive(Deserialize)]
struct Pressed {
    keys: Vec<[u8; 2]>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("library/digests", digests(oracle));
    book.write("library/pulses", pulses(oracle));
    book.write("library/keys", keys(oracle));

    let codes: BTreeMap<String, String> = oracle.ask("library codes").expect("it has no troubles");
    let mut case = Case::new("codes");
    for (name, code) in codes {
        case.add(&name, quote(code.as_bytes()));
    }
    book.write("library/codes", vec![case]);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn digests(oracle: &mut Oracle) -> Vec<Case> {
    let mut chance = Chance::new(1);
    let mut cases = Vec::new();
    for kind in ["8", "8-reflected", "16"] {
        // The numbers of three sensors that Momentum hears, and some that nobody uses.
        let mut numbers = vec![(0x98, 0x3E), (0x98, 0xF1), (0x31, 0xF4)];
        let most = if kind == "16" { 0x1_0000 } else { 0x100 };
        numbers.extend((0..how_many(5)).map(|_| (chance.below(most), chance.below(most))));
        for (generator, key) in numbers {
            let length = 1 + chance.below(9);
            let question = format!("{kind} {generator} {key} {}", hex(&chance.bytes(length)));
            let Ok(Sum { sum }) = oracle.ask(&format!("library digest {question}")) else { continue };
            let mut case = Case::new(question);
            case.add("sum", sum);
            cases.push(case);
        }
    }
    cases
}

/// What makes pulses out of bits, and what joins them. The name of each case is the question.
fn pulses(oracle: &mut Oracle) -> Vec<Case> {
    let mut chance = Chance::new(2);
    let mut questions = vec!["manchester 500 1".to_owned(), "manchester 500 0".to_owned()];
    for _ in 0..how_many(8) {
        let count = 1 + chance.below(24);
        let bits: String = (0..count).map(|_| chance.one_of(&["0", "1"])).collect();
        questions.push(format!("manchester {} {bits}", 100 + chance.below(900)));
    }
    for _ in 0..how_many(10) {
        let side = chance.one_of(&["left", "right"]);
        let count = 1 + chance.below(40);
        let length = 50 + chance.below(500);
        questions.push(format!("spread {side} {count} {length} {}", hex(&chance.bytes(count.div_ceil(8)))));
    }
    for _ in 0..how_many(8) {
        let mut heard: Vec<i32> = Vec::new();
        for _ in 0..4 + chance.below(16) {
            // Most come in turn, and some twice at the same level.
            let before = heard.last().map_or(-1, |pulse| pulse.signum());
            let level = if chance.is_one_in(4) { before } else { -before };
            let most = if chance.is_one_in(3) { 60 } else { 900 };
            heard.push(level * (1 + chance.below(most) as i32));
        }
        questions.push(format!("filter {} {}", chance.one_of(&[0, 30, 50]), words(&heard)));
        // A timer gives two at a time, and those are not of the same level.
        let pairs: Vec<i32> =
            heard.as_chunks().0.iter().flat_map(|&[first, next]| [first, -first.signum() * next.abs()]).collect();
        questions.push(format!("join {}", words(&pairs)));
    }
    let mut cases = Vec::new();
    for question in questions {
        let Ok(Sent { pulses }) = oracle.ask(&format!("library {question}")) else { continue };
        let mut case = Case::new(question);
        case.add("pulses", words(&pulses));
        cases.push(case);
    }
    cases
}

fn keys(oracle: &mut Oracle) -> Vec<Case> {
    const PRESSED: [(&str, &[&str]); 15] = [
        ("letters", &["a~ 0"]),
        ("control keys", &["\x01\x03\x04\x07\x08\x0b\x0c\x15\x17\x7f", "\t", "\r"]),
        ("arrows", &["\x1b[A\x1b[B\x1b[C\x1b[D"]),
        ("the two ends", &["\x1b[H\x1b[F"]),
        ("arrows with ctrl", &["\x1b[1;5A\x1b[1;5B\x1b[1;5C\x1b[1;5D"]),
        ("the two ends with alt", &["\x1b[1;3H\x1b[1;3F"]),
        (
            "right with each modifier",
            &["\x1b[1;1C\x1b[1;2C\x1b[1;3C\x1b[1;4C\x1b[1;5C\x1b[1;6C\x1b[1;7C\x1b[1;8C\x1b[1;9C"],
        ),
        ("alt and a letter", &["\x1bb\x1bf\x1b\x7f"]),
        ("esc alone", &["\x1b", "a"]),
        ("esc twice", &["\x1b\x1b", "a"]),
        ("a sequence that does not end", &["\x1b[", "a", "\x1b[1;5", "b"]),
        ("a key without a name", &["\x1b[Za"]),
        ("a key with a number", &["\x1b[3~a"]),
        ("arrows of another mode", &["\x1bOA"]),
        ("a letter of two bytes", &["é"]),
    ];
    let mut cases = Vec::new();
    for (name, moments) in PRESSED {
        let moments: Vec<String> = moments.iter().map(|moment| hex(moment.as_bytes())).collect();
        let Ok(Pressed { keys }) = oracle.ask(&format!("library keys {}", moments.join(" "))) else { continue };
        let mut case = Case::new(name);
        for moment in moments {
            case.add("bytes", moment);
        }
        for [modifiers, key] in keys {
            case.add("key", format!("{modifiers} {key:02X}"));
        }
        cases.push(case);
    }
    cases
}
