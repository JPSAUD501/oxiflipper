// SPDX-License-Identifier: GPL-3.0-only

//! Asks the oracle about Momentum's own captures and some of ours, and writes the answers to `crates/golden/recorded`.
//! `make -C tools/oracle record` runs it. Name areas after it to record only those.

#![forbid(unsafe_code)]

mod badusb;
mod bluetooth;
mod cc1101;
mod ccid;
mod chance;
mod console;
mod expansion;
mod findmy;
mod format;
mod gps;
mod ibutton;
mod infrared;
mod lfrfid;
mod lfrfid_blank;
mod lfrfid_tools;
mod library;
mod nfc;
mod nfc_base;
mod nfc_cards;
mod nfc_chip;
mod nfc_describe;
mod nfc_desfire;
mod nfc_felica;
mod nfc_known;
mod nfc_talk;
mod nfc_ultralight;
mod old_settings;
mod packs;
mod subghz;
mod subghz_engine;
mod subghz_raw;
mod subghz_tires_and_pages;
mod subghz_use;
mod subghz_weather;
mod toolbox;
mod u2f;

use std::path::{Path, PathBuf};

use oxiflipper_golden::{Case, Golden};
use oxiflipper_oracle::Oracle;

type Record = fn(&mut Oracle, &mut Book);

/// The folder of each area, and who writes in it.
const AREAS: &[(&str, &[Record])] = &[
    ("badusb", &[badusb::record]),
    ("bluetooth", &[bluetooth::record]),
    ("ccid", &[ccid::record]),
    ("console", &[console::record]),
    ("expansion", &[expansion::record]),
    ("findmy", &[findmy::record]),
    ("format", &[format::record]),
    ("gps", &[gps::record]),
    ("infrared", &[infrared::record]),
    ("lfrfid", &[lfrfid::record, lfrfid_blank::record]),
    ("lfrfid_tools", &[lfrfid_tools::record]),
    ("library", &[library::record]),
    (
        "subghz",
        &[
            subghz::record,
            subghz_raw::record,
            subghz_use::record,
            subghz_weather::record,
            subghz_tires_and_pages::record,
        ],
    ),
    ("subghz-engine", &[subghz_engine::record]),
    ("nfc", &[nfc::record, nfc_talk::record, nfc_describe::record]),
    ("nfc-base", &[nfc_base::record]),
    ("nfc-cards", &[nfc_known::record]),
    ("nfc-chip", &[nfc_chip::record]),
    ("nfc-desfire", &[nfc_desfire::record]),
    ("nfc-felica", &[nfc_felica::record]),
    ("nfc-ultralight", &[nfc_ultralight::record]),
    ("cc1101", &[cc1101::record]),
    ("ibutton", &[ibutton::record]),
    ("u2f", &[u2f::record]),
    ("packs", &[packs::record]),
    ("old-settings", &[old_settings::record]),
    ("toolbox", &[toolbox::record]),
];

const COMMENT: &str = "The answers of Momentum mntm-012 (e1784e7), GPL-3.0, to its own captures and to made-up ones.
Made by tools/oracle. Do not edit: `make -C tools/oracle record`.";

fn main() {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let mut oracle = Oracle::start();
    let mut book = Book::default();
    for (name, records) in AREAS {
        if wanted.is_empty() || wanted.iter().any(|area| area == name) {
            // So that a file that is no longer written does not stay behind.
            let folder = oxiflipper_golden::folder().join(name);
            if folder.exists() {
                std::fs::remove_dir_all(folder).expect("the folder can be emptied");
            }
            for record in *records {
                record(&mut oracle, &mut book);
            }
        }
    }

    let troubles = oracle.finish();
    println!("\nTo look at: {}", troubles.len());
    for trouble in troubles {
        println!("- {trouble}");
    }
    println!("\n{} bytes in all", book.size);
}

/// Where the golden files go.
#[derive(Default)]
pub struct Book {
    size: usize,
}

impl Book {
    pub fn write(&mut self, name: &str, cases: Vec<Case>) {
        let mut golden = Golden::new(COMMENT);
        let count = cases.len();
        for case in cases {
            golden.add(case);
        }
        let path = oxiflipper_golden::folder().join(name).with_extension("golden");
        let text = golden.to_string();
        std::fs::create_dir_all(path.parent().expect("it is in a folder")).expect("the folder can be made");
        std::fs::write(&path, &text).expect("the file can be written");
        println!("{name}: {count} cases, {} bytes", text.len());
        self.size += text.len();
    }
}

/// The files of a folder, in the order of their names.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file()).collect();
    files.sort();
    files
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The oracle writes each byte as one character.
fn bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).expect("a byte")).collect()
}

/// Two pulses of the same level in a row become one, as they would in the air.
fn merge(pulses: Vec<i32>) -> Vec<i32> {
    let mut merged: Vec<i32> = Vec::new();
    for pulse in pulses {
        match merged.last_mut() {
            Some(last) if last.signum() == pulse.signum() => *last += pulse,
            _ => merged.push(pulse),
        }
    }
    merged
}

fn words(pulses: &[i32]) -> String {
    pulses.iter().map(i32::to_string).collect::<Vec<_>>().join(" ")
}
