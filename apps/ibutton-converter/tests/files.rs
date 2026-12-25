// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_ibutton_converter::IButtonConverter;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

const GATE: &str = "Filetype: Flipper iButton key\nVersion: 2\nProtocol: Metakom\nData: 27 4B 8D 12\n";

#[test]
fn the_blank_is_a_key_that_both_firmwares_open_and_the_first_one_stays() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/ibutton/Gate.ibtn", GATE.as_bytes());
    let file = "/ext/ibutton/Gate.ibtn";
    let mut stage = Stage::<IButtonConverter>::with_file(slot, file, Language::English, Turn::Landscape);
    // See the first way, and save it.
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.type_text("Gate");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    stage.type_text("Blank");
    assert_eq!(stage.slot().text(file), Some(GATE));
    let blank = stage.slot().text("/ext/ibutton/Blank.ibtn").expect("it is saved");
    let fields: Vec<&str> = blank.lines().filter(|line| !line.starts_with('#')).collect();
    let theirs =
        ["Filetype: Flipper iButton key", "Version: 2", "Protocol: DS1990", "Rom Data: 01 27 4B 8D 12 00 00 D6"];
    assert_eq!(fields, theirs);
}
