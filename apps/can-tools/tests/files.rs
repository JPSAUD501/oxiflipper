// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the files, by the keys that a person presses.

use oxiflipper_can_tools::CanTools;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

/// As Momentum's app writes it.
fn file(name: &str, id: &str, start: u8, unit: &str) -> String {
    format!(
        "Filetype: DBC_SIGNAL\nVersion: 1\nSignalName: {name}\nCanID: {id}\nStartBit: {start}\nBitLength: 8\n\
         Endianness: l\nSignedness: u\nOffset: 0\nScalar: 1\nUnit: {unit}\nMin: 0\nMax: 0\n"
    )
}

fn stage(files: &[(&str, &str)]) -> Stage<CanTools> {
    let mut slot = Slot::new(Card::In(&[]));
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<CanTools>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn names(stage: &Stage<CanTools>) -> Vec<&str> {
    stage.slot().names().collect()
}

const NEW: &[Key] = &[Key::Up, Key::Ok];
/// Opens the first signal.
const EDIT: &[Key] = &[Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok];
const SAVE: &[Key] = &[Key::Up, Key::Ok];

#[test]
fn a_new_signal_is_a_file_that_momentum_opens() {
    let mut stage = stage(&[]);
    press(&mut stage, NEW);
    press(&mut stage, SAVE);
    // What is missing is asked for, one after the other.
    stage.type_text("Pump current");
    press(&mut stage, &[Key::Ok]);
    stage.type_text("2c1");
    press(&mut stage, &[Key::Ok]);
    assert_eq!(names(&stage), ["Pump_current.txt"]);
    // One space is the unit that is not there.
    assert_eq!(stage.slot().text("Pump_current.txt"), Some(file("Pump current", "0x2C1", 0, " ").as_str()));
}

#[test]
fn a_name_that_is_taken_takes_nothing() {
    let oil = file("Oil temp", "0x2C1", 0, "C");
    let mut stage = stage(&[("Oil_temp.txt", &oil)]);
    press(&mut stage, NEW);
    press(&mut stage, &[Key::Ok]);
    stage.type_text("oil TEMP");
    assert!(stage.is_typing(), "it is the name of the other one");
    press(&mut stage, &[Key::Back]);
    // This is another name for a person, and the same one for a file.
    press(&mut stage, &[Key::Ok]);
    stage.type_text("Oil_temp");
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("100");
    press(&mut stage, &[Key::Up]);
    press(&mut stage, SAVE);
    assert_eq!(names(&stage).len(), 2);
    assert_eq!(stage.slot().text("Oil_temp.txt"), Some(oil.as_str()));
}

#[test]
fn an_edited_signal_stays_in_its_file() {
    // The name of the file is not the one that the signal would give it.
    let mut stage = stage(&[("mine.txt", &file("Oil temp", "705", 0, "C"))]);
    press(&mut stage, EDIT);
    press(&mut stage, &[Key::Down, Key::Down, Key::Down, Key::Ok]);
    stage.type_text("16");
    press(&mut stage, &[Key::Up, Key::Up, Key::Up]);
    press(&mut stage, SAVE);
    assert_eq!(names(&stage), ["mine.txt"]);
    assert_eq!(stage.slot().text("mine.txt"), Some(file("Oil temp", "0x2C1", 16, "C").as_str()));
}

#[test]
fn a_new_name_is_never_two_files_and_a_full_card_loses_nothing() {
    let oil = file("Oil temp", "0x2C1", 0, "C");
    let mut stage = stage(&[("Oil_temp.txt", &oil)]);
    press(&mut stage, EDIT);
    press(&mut stage, &[Key::Ok]);
    stage.type_text("Coolant");
    stage.change_slot(|slot| slot.room = Some(20));
    press(&mut stage, SAVE);
    assert_eq!(names(&stage), ["Coolant.txt"]);
    assert_eq!(stage.slot().text("Coolant.txt"), Some(oil.as_str()));
    // What was typed is still there, so with room it is only Save again.
    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[Key::Back, Key::Ok]);
    assert_eq!(names(&stage), ["Coolant.txt"]);
    assert_eq!(stage.slot().text("Coolant.txt"), Some(file("Coolant", "0x2C1", 0, "C").as_str()));
}

#[test]
fn only_the_signal_in_the_question_is_deleted() {
    let files = [("A.txt", file("Alpha", "1", 0, "C")), ("B.txt", file("Beta", "2", 0, "C"))];
    let mut stage = stage(&[(files[0].0, &files[0].1), (files[1].0, &files[1].1)]);
    press(&mut stage, EDIT);
    // The first answer keeps it, and the list of fields is there again on the same row.
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok, Key::Ok]);
    assert_eq!(names(&stage).len(), 2);
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(names(&stage), ["B.txt"]);
}

#[test]
fn a_signal_from_elsewhere_is_saved_here() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/Oil.txt", file("Oil temp", "0x2C1", 0, "C").as_bytes());
    let mut stage = Stage::<CanTools>::with_file(slot, "/ext/Oil.txt", Language::English, Turn::Landscape);
    press(&mut stage, SAVE);
    assert_eq!(names(&stage), ["Oil_temp.txt"]);
}

/// It is read in pieces, and a line may end anywhere in them. What is known of the signal is on the screen.
#[test]
fn a_long_log_says_the_same_as_its_messages_alone() {
    let end = "(1700000001.000000) can0 2C1#07\n(1700000002.000000) can0 2C1#05";
    let last = |log: &str| {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("Oil.txt", file("Oil temp", "0x2C1", 0, "C").as_bytes());
        slot.choose("/ext/drive.log", log.as_bytes());
        let mut stage = Stage::<CanTools>::with_file(slot, "/ext/drive.log", Language::English, Turn::Landscape);
        stage.wait(3000);
        press(&mut stage, &[Key::Down, Key::Ok]);
        stage.draw()
    };
    let short = last(end);
    let mut long = "(1700000001.000000) can0 1FF#0102030405060708\n".repeat(400);
    long.push_str(&"x".repeat(500));
    long.push('\n');
    long.push_str(end);
    assert!(short == last(&long));
}

#[test]
fn back_stops_a_log_and_it_goes_on_from_there() {
    let log = "(1700000001.000000) can0 2C1#07\n".repeat(10_000);
    let open = || {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("Oil.txt", file("Oil temp", "0x2C1", 0, "C").as_bytes());
        slot.choose("/ext/drive.log", log.as_bytes());
        Stage::<CanTools>::with_file(slot, "/ext/drive.log", Language::English, Turn::Landscape)
    };
    let mut whole = open();
    whole.wait(60_000);
    let mut stopped = open();
    press(&mut stopped, &[Key::Back]);
    let before = stopped.draw();
    stopped.wait(60_000);
    assert!(!stopped.has_left() && stopped.draw() == before);
    press(&mut stopped, &[Key::Ok]);
    stopped.wait(60_000);
    assert!(stopped.draw() == whole.draw());
}

#[test]
fn a_number_typed_with_a_comma_is_a_dot_in_the_file() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("Oil.txt", file("Oil temp", "0x2C1", 0, "C").as_bytes());
    let mut stage = Stage::<CanTools>::new(slot, Language::Portuguese, Turn::Landscape);
    press(&mut stage, EDIT);
    press(&mut stage, &[Key::Down; 7]);
    press(&mut stage, &[Key::Ok]);
    stage.type_text("0,25");
    press(&mut stage, &[Key::Up; 7]);
    press(&mut stage, SAVE);
    assert!(stage.slot().text("Oil.txt").is_some_and(|text| text.contains("\nScalar: 0.25\n")));
}
