// SPDX-License-Identifier: GPL-3.0-only

//! Signals that no protocol understands: RAW files, which keep each pulse, and BinRAW ones, which keep bits.

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::subghz::{CAPTURES, Encoded, Heard, Signal, body, raw_pulses, status};
use crate::{Book, bytes, files_in, read, words};

const HEADER: &str = "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\nProtocol: RAW\n";

/// More than this, and a file of BinRAW says nothing that a shorter one does not.
const LONGEST_BINRAW: usize = 400;

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = played(oracle);
    book.write("subghz/raw_played", cases);
    let cases = captured(oracle);
    book.write("subghz/raw_captured", cases);
    let cases = binraw(oracle);
    book.write("subghz/binraw", cases);
}

/// Pulses that all have another length.
fn many(count: usize) -> Vec<i32> {
    let count = i32::try_from(count).expect("it is a small number");
    (0..count).map(|i| if i % 2 == 0 { 100 + i } else { -100 - i }).collect()
}

fn played(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Played {
        status: i32,
        ends: Option<bool>,
        pulses: Option<Vec<i32>>,
    }

    let long = format!("RAW_Data: {}\n", words(&many(3000)));
    let mut cases = Vec::new();
    for (name, rest) in [
        ("two lines", "RAW_Data: 100 -200 300 -400\nRAW_Data: 500 -600\n"),
        ("the level is the same in two lines", "RAW_Data: 100 -200 300\nRAW_Data: 400 -500\n"),
        ("it starts low", "RAW_Data: -100 200 -300\n"),
        ("a zero", "RAW_Data: 100 -200 0 300 -400\nRAW_Data: 500 -600\n"),
        ("more than a second", "RAW_Data: 100 -1000000 1000001 -3000000 300\n"),
        ("more than 32 bits", "RAW_Data: 100 -200 5000000000 -300\nRAW_Data: 400 -500\n"),
        ("commas", "RAW_Data: 100, -200, 300 -400\n"),
        ("something that is no number", "RAW_Data: 100 -200 x 300\nRAW_Data: 400 -500\n"),
        ("an empty line", "RAW_Data: 100 -200\n\nRAW_Data: 300 -400\n"),
        ("a comment", "RAW_Data: 100 -200\n# 300\nRAW_Data: 400 -500\n"),
        ("lines that end as in Windows", "RAW_Data: 100 -200\r\nRAW_Data: 300 -400\r\n"),
        ("no end of the last line", "RAW_Data: 100 -200"),
        ("no pulses", ""),
        ("3000 pulses in one line", &long),
    ] {
        let file = format!("{HEADER}{rest}");
        let Ok(played) = oracle.ask::<Played>(&format!("subghz play {}", quote(file.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        if rest.len() > 1000 {
            case.add("rest_of_the_file", "3000 pulses of 100, -101, 102 and so on");
            case.add("sends_all", played.pulses.is_some_and(|pulses| pulses == many(3000)));
        } else {
            case.add("rest_of_the_file", quote(rest.as_bytes()));
            if played.status != 0 {
                case.add("status", status(played.status));
            }
            if let Some(pulses) = played.pulses {
                case.add("sent", words(&pulses));
            }
        }
        if played.ends == Some(false) {
            case.add("ends", false);
        }
        cases.push(case);
    }
    cases
}

fn captured(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Captured {
        samples: usize,
        file: String,
    }

    let long = many(1100);
    let mut cases = Vec::new();
    for (name, pulses) in [
        ("a few", [100, -200, 300, -400].as_slice()),
        ("it starts low", &[-100, 200, -300]),
        ("short ones", &[100, -50, 300, -51, 500, -49, 700, -800]),
        ("two of the same level", &[100, -200, -300, 400, 500, -600]),
        ("a second and more", &[100, -999_999, 200, -1_000_000, 300, -400]),
        ("nothing", &[]),
        ("1100 of them", &long),
    ] {
        let Ok(captured) = oracle.ask::<Captured>(&format!("subghz capture {}", words(pulses))) else { continue };
        let lines: Vec<&str> = captured.file.strip_prefix(HEADER).expect("the header is ours").lines().collect();
        let mut case = Case::new(name);
        case.add("samples", captured.samples);
        if pulses.len() > 1000 {
            case.add("heard", "1100 pulses of 100, -101, 102 and so on");
            case.add("is_the_same", raw_pulses(&captured.file) == pulses);
            let sizes = lines.iter().map(|line| (line.split(' ').count() - 1).to_string());
            case.add("pulses_in_a_line", sizes.collect::<Vec<_>>().join(" "));
        } else {
            case.add("heard", words(pulses));
            for line in lines {
                case.add("line", line);
            }
        }
        cases.push(case);
    }
    cases
}

/// Every raw capture of Momentum. What comes out is sent again, too.
fn binraw(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for path in files_in(&oracle.momentum(CAPTURES)) {
        let file = read(&path);
        let pulses = raw_pulses(&file);
        let name = path.file_stem().and_then(|name| name.to_str()).expect("the names are plain");
        // It keeps this many pulses, and what it does with the last of a longer signal is chance.
        if pulses.is_empty() || pulses.len() > 2048 {
            continue;
        }
        let Ok(heard) = oracle.ask::<Heard>(&format!("subghz binraw {}", words(&pulses))) else { continue };
        let mut case = Case::new(name);
        let Some(message) = heard.heard.first() else {
            case.add("heard", "nothing");
            cases.push(case);
            continue;
        };
        if message.file.len() > LONGEST_BINRAW {
            continue;
        }
        case.add("heard", quote(&bytes(body(&message.file))));
        case.add("text", quote(&bytes(&message.text)));
        if let Ok(encoded) = oracle.ask::<Encoded>(&format!("subghz encode {}", quote(&bytes(&message.file))))
            && encoded.status == 0
        {
            let signal = Signal::of(&encoded.pulses);
            case.add("round", pack_pulses(signal.round));
            case.add("rounds", signal.rounds);
        }
        cases.push(case);
    }
    cases
}
