// SPDX-License-Identifier: GPL-3.0-only

//! Every file of tests here, in one program: each program of its own would link the whole device again.

mod common;
#[path = "common/plain.rs"]
mod plain;

mod asks;
mod blanks;
mod bluetooth;
mod buses;
mod cards;
mod computer;
mod device;
mod files;
mod folders;
mod frames;
mod infrared;
mod known;
mod libraries;
mod next;
mod nfc;
mod pins;
mod programs;
mod secrets;
mod sensors;
mod signals;
mod sound;
mod subghz;
mod time;
mod typing;

/// Cargo looks for no other file, so one that is missing above would never run.
#[test]
fn every_file_is_in_the_program() {
    let program = include_str!("all.rs");
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")).expect("the folder is there") {
        let name = file.expect("it can be read").file_name().into_string().expect("it is plain text");
        if let Some(name) = name.strip_suffix(".rs").filter(|name| *name != "all") {
            assert!(program.contains(&format!("\nmod {name};")), "{name}.rs is not in all.rs");
        }
    }
}
