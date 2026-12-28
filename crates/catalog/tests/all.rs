// SPDX-License-Identifier: GPL-3.0-only

//! Every file of tests here, in one program: each program of its own would link the whole device again.

#[path = "../../../protocols/u2f/tests/support/mod.rs"]
mod chip;
#[path = "../../update/tests/common/mod.rs"]
mod common;
mod device;
mod shelf;

mod back;
mod badusb;
mod computer;
mod connection;
mod diagnostics;
mod files;
mod find;
mod home;
mod home_card;
mod ibutton;
mod infrared;
mod kept;
mod late;
mod lent;
mod lent_disk;
mod lock;
mod login;
mod look;
mod mods;
mod nfc;
mod opening;
mod parts;
mod pins;
mod rfid;
mod screens;
mod settings;
mod subghz;
mod taken;
mod update;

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
