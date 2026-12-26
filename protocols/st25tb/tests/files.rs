// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files of ST25TB cards against what Momentum makes of them.

use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};
use oxiflipper_st25tb::{Loading, Memory, Model, Place};

fn opened(file: &str) -> Result<Memory, Error> {
    let mut loading = Loading::default();
    load(file.as_bytes(), Protocol::St25tb, &mut loading)?;
    Ok(loading.into_memory())
}

fn save_again(file: &str) -> Result<String, Error> {
    let memory = opened(file)?;
    let mut writer = save(&memory);
    let mut text = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return Ok(String::from_utf8(text).expect("a file is text")),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn recorded() -> (String, String) {
    let golden = open("nfc/files");
    let case = golden.cases().iter().find(|case| case.name() == "ST25TB").expect("it was recorded");
    let text = |key| String::from_utf8(case.quoted(key)).expect("it is text");
    (text("file"), format!("Filetype: Flipper NFC device\nVersion: 4\n{}", text("saved")))
}

fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    let (file, saved) = recorded();
    let ours = save_again(&file).expect("Momentum opens it");
    assert_eq!(without_types(&ours), saved);
    assert_eq!(save_again(&ours), Ok(ours));
    let memory = opened(&file).expect("it opens");
    assert_eq!(memory.model, Model::St25tb512At);
    assert_eq!(memory.get(Place::Block(5)), Some([5, 6, 7, 8]));
}

#[test]
fn a_block_that_was_not_read_stays_unknown() {
    let (file, _) = recorded();
    let file = file.replace("Block 7: 07 08 09 0A", "Block 7: ?? ?? ?? ??");
    let memory = opened(&file).expect("it opens");
    assert_eq!(memory.missing().collect::<Vec<_>>(), [Place::Block(7)]);
    assert!(save_again(&file).expect("it opens").contains("\nBlock 7: ?? ?? ?? ??\n"));
}

#[test]
fn a_fault_says_what_it_is() {
    let (file, _) = recorded();
    let fault = |from: &str, to: &str| save_again(&file.replace(from, to)).map_err(|error| error.fault).err();
    assert_eq!(fault("ST25TB Type: 512AT\n", ""), Some(Fault::Missing("ST25TB Type")));
    assert_eq!(fault("Type: 512AT", "Type: 1024"), Some(Fault::Unknown));
    assert_eq!(fault("Block 9: 09 0A 0B 0C\n", ""), Some(Fault::Missing("Block")));
    assert_eq!(fault("Block 9: 09 0A 0B 0C", "Block 9: 09 0A 0B"), Some(Fault::TooFew));
    assert_eq!(fault("System OTP Block: FF FF FF FF\n", ""), Some(Fault::Missing("System OTP Block")));
}
