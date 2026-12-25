// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the file, by the keys that a person presses.

use oxiflipper_design::{Key, Turn};
use oxiflipper_hex_editor::HexEditor;
use oxiflipper_kit::{App, Card, Language, Rights};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "/ext/data.bin";

fn stage(bytes: &[u8]) -> Stage<HexEditor> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, bytes);
    Stage::with_file(slot, FILE, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<HexEditor>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn open_menu(stage: &mut Stage<HexEditor>) {
    stage.hold(Key::Ok, 600);
}

fn file(stage: &Stage<HexEditor>) -> &[u8] {
    stage.slot().bytes(FILE).expect("the file is there")
}

#[test]
fn one_byte_changes_in_its_place_and_can_be_put_back() {
    let bytes: Vec<u8> = (0..5000_u32).map(|at| (at * 7) as u8).collect();
    let mut stage = stage(&bytes);
    press(&mut stage, &[Key::Down, Key::Right, Key::Ok, Key::Up, Key::Right]);
    assert_eq!(file(&stage), bytes, "nothing is written before OK");
    press(&mut stage, &[Key::Ok]);
    let at = file(&stage).iter().zip(&bytes).position(|(new, old)| new != old).expect("one is different");
    let mut wanted = bytes.clone();
    wanted[at] = wanted[at].wrapping_add(17);
    assert_eq!(file(&stage), wanted);

    open_menu(&mut stage);
    press(&mut stage, &[Key::Ok]);
    assert_eq!(file(&stage), bytes);
}

#[test]
fn back_leaves_a_change_out_and_the_file_open() {
    let mut stage = stage(b"some text");
    press(&mut stage, &[Key::Ok, Key::Right, Key::Back]);
    assert!(!stage.has_left());
    press(&mut stage, &[Key::Ok, Key::Left, Key::Ok]);
    assert_eq!(file(&stage), b"rome text");
}

#[test]
fn text_that_is_typed_never_makes_the_file_longer() {
    let mut stage = stage(b"abcdef");
    let type_text = |stage: &mut Stage<HexEditor>, text| {
        open_menu(stage);
        press(stage, &[Key::Down, Key::Ok]);
        stage.type_text(text);
    };
    type_text(&mut stage, "XYZ");
    assert_eq!(file(&stage), b"XYZdef");
    // There is an undo above it now. Two letters are four bytes, and there is room for three.
    open_menu(&mut stage);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    stage.type_text("éé");
    assert_eq!(file(&stage), b"XYZdef");
}

#[test]
fn without_the_right_to_write_the_file_stays_open_as_it_was() {
    let mut stage = stage(b"some text");
    stage.allow(Rights::NONE);
    press(&mut stage, &[Key::Ok, Key::Right, Key::Ok]);
    assert_eq!(file(&stage), b"some text");
    // Back goes from what went wrong to the file.
    press(&mut stage, &[Key::Back]);
    assert!(!stage.has_left());
    stage.allow(HexEditor::RIGHTS);
    press(&mut stage, &[Key::Ok, Key::Right, Key::Ok]);
    assert_eq!(file(&stage), b"tome text");
}
