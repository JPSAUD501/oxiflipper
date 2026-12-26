// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, words};

#[derive(Deserialize)]
struct Written {
    field: Vec<i32>,
}

#[derive(Deserialize)]
struct Opened {
    is_raw: bool,
    frequency: Option<f64>,
    duty_cycle: Option<f64>,
    waves: Option<Vec<i32>>,
    is_whole: Option<bool>,
}

#[derive(Deserialize)]
struct Saved {
    file: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("lfrfid_tools/t5577", t5577(oracle));
    book.write("lfrfid_tools/em4305", em4305(oracle));
    book.write("lfrfid_tools/settings", settings(oracle));
    book.write("lfrfid_tools/raw", raw(oracle));
}

/// The field while one block, or one word, is written. The first block of the card EM4100 5800856402 is here as it is and
/// with a password, and its others, and the block of the password.
fn t5577(oracle: &mut Oracle) -> Vec<Case> {
    const WRITES: [(usize, usize, u32, Option<u32>); 17] = [
        (0, 0, 0x0014_8040, None),
        (0, 0, 0x0014_8050, None),
        (0, 1, 0xFFAA_2004, None),
        (0, 2, 0x54C4_80A0, None),
        (0, 7, 0x1234_5678, None),
        (0, 7, 0, None),
        (0, 0, 0x0014_8040, Some(0)),
        (0, 0, 0x0014_8040, Some(0x1234_5678)),
        (0, 0, 0x0014_8050, Some(0x1234_5678)),
        (0, 0, 0x0014_8050, Some(0xCAFE_BABE)),
        (0, 1, 0xFFAA_2004, Some(0x1234_5678)),
        (0, 2, 0x54C4_80A0, Some(0x1234_5678)),
        (0, 1, 0xFFAA_2004, Some(0xCAFE_BABE)),
        (0, 2, 0x54C4_80A0, Some(0xCAFE_BABE)),
        (0, 7, 0xCAFE_BABE, Some(0x1234_5678)),
        (0, 7, 0, Some(0x1234_5678)),
        (1, 3, 0x89AB_CDEF, Some(0x1234_5678)),
    ];
    let mut cases = Vec::new();
    for (page, at, data, password) in WRITES {
        let mut blocks = [0; 8];
        blocks[at] = data;
        let word = password.map_or("\"\"".to_owned(), |password| format!("{password:08X}"));
        let question =
            format!("lfrfid_tools t5577 {page} {} {word} {}", 1 << at, blocks.map(|block| block.to_string()).join(" "));
        let Ok(written) = oracle.ask::<Written>(&question) else { continue };
        let name = format!("{at} {data:08X}{}", if page == 1 { " of page 1" } else { "" });
        let mut case = Case::new(password.map_or(name.clone(), |password| format!("{name} with {password:08X}")));
        case.add("field", pack_pulses(&written.field));
        cases.push(case);
    }
    cases
}

/// The bits of every setting in the word that has them all, by the name that Momentum gives it.
fn settings(oracle: &mut Oracle) -> Vec<Case> {
    let Ok(settings) = oracle.ask::<BTreeMap<String, u32>>("lfrfid_tools settings") else { return Vec::new() };
    let mut case = Case::new("bits");
    for (name, bits) in settings {
        case.add(&name, format!("{bits:08X}"));
    }
    vec![case]
}

fn em4305(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (at, data) in [(4, 0x0001_805F_u32), (5, 0x2004_55FF), (6, 0x0501_232A)] {
        let mut image = [0; 16];
        image[at] = data;
        let question = format!("lfrfid_tools em4305 {} {}", 1 << at, image.map(|word| word.to_string()).join(" "));
        let Ok(written) = oracle.ask::<Written>(&question) else { continue };
        let mut case = Case::new(format!("{at} {data:08X}"));
        case.add("field", pack_pulses(&written.field));
        cases.push(case);
    }
    cases
}

fn raw(oracle: &mut Oracle) -> Vec<Case> {
    let header = |version: u32, chunk: u32| {
        let numbers = [0x4C46_4952, version, 125_000_f32.to_bits(), 0.5_f32.to_bits(), chunk];
        numbers.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>()
    };
    let with = |start: Vec<u8>, rest: &[u8]| [start, rest.to_vec()].concat();
    let save = |oracle: &mut Oracle, frequency: u32, waves: &[i32]| {
        let saved: Saved =
            oracle.ask(&format!("lfrfid_tools save_raw {frequency} {}", words(waves))).expect("it can be saved");
        (0..saved.file.len()).step_by(2).map(|i| u8::from_str_radix(&saved.file[i..i + 2], 16).expect("hex")).collect()
    };
    // Lengths of one to five bytes, and more of them than fit in one buffer.
    let some = [256, 512, 1, 127, 128, 16_383, 16_384, 2_097_152, 300_000_000, 600_000_000];
    let many: Vec<i32> = (0..210).flat_map(|i| [300_000_000 + i, 600_000_000 + i]).collect();
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("some waves", save(oracle, 125_000, &some)),
        ("as a card that turns the phase", save(oracle, 62_500, &[256, 512, 300, 512])),
        ("more than one buffer", save(oracle, 125_000, &many)),
        ("a wave with nothing low", with(header(1, 2048), &[2, 0, 0, 0, 100, 100])),
        ("another kind of file", b"Filetype: Flipper RFID key\n".to_vec()),
        ("another version", with(header(2, 2048), &[2, 0, 0, 0, 1, 2])),
        ("a buffer longer than the start says", with(header(1, 4), &[5, 0, 0, 0, 1, 2, 3, 4, 5])),
        ("a buffer that ends in a wave", with(header(1, 2048), &[3, 0, 0, 0, 1, 2, 3])),
        ("a file that ends in a buffer", with(header(1, 2048), &[6, 0, 0, 0, 1, 2, 3, 4])),
    ];
    let mut cases = Vec::new();
    for (name, file) in files {
        let Ok(opened) = oracle.ask::<Opened>(&format!("lfrfid_tools open_raw {}", quote(&file))) else { continue };
        let mut case = Case::new(name);
        case.add("file", file.iter().map(|byte| format!("{byte:02X}")).collect::<String>());
        case.add("is_raw", opened.is_raw);
        if let (Some(frequency), Some(duty)) = (opened.frequency, opened.duty_cycle) {
            case.add("field", format!("{frequency} {duty}"));
        }
        if let Some(waves) = opened.waves.filter(|waves| !waves.is_empty()) {
            case.add("waves", pack_pulses(&waves));
        }
        if let Some(is_whole) = opened.is_whole {
            case.add("is_whole", is_whole);
        }
        cases.push(case);
    }
    cases
}
