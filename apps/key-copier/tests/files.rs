// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the files, by the keys that a person presses.

use oxiflipper_design::{Key, Turn};
use oxiflipper_golden::unquote;
use oxiflipper_key_copier::KeyCopier;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

const OPEN: &[Key] = &[Key::Down, Key::Ok, Key::Ok];

fn slot(files: &[(&str, &str)]) -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    slot
}

fn stage(files: &[(&str, &str)]) -> Stage<KeyCopier> {
    Stage::new(slot(files), Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<KeyCopier>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn names(stage: &Stage<KeyCopier>) -> Vec<&str> {
    stage.slot().names().collect()
}

/// The recorded file of each format, which has a random key in it.
fn recorded() -> Vec<(String, String)> {
    let golden = oxiflipper_golden::open("apps/keys");
    let files = golden.cases().iter().map(|case| {
        let (_, text) = case.get("save").split_once(", ").expect("a file");
        (case.get("name").to_owned(), String::from_utf8(unquote(text)).expect("a text"))
    });
    files.collect()
}

/// Momentum's app reads one digit of each cut, so it does not read all of these itself.
#[test]
fn a_file_of_momentum_is_read_and_written_as_it_is() {
    for (name, text) in recorded() {
        let mut stage = stage(&[("Home.keycopy", &text)]);
        press(&mut stage, OPEN);
        press(&mut stage, &[Key::Ok]);
        stage.type_text("Copy");
        assert_eq!(stage.slot().text("Copy.keycopy"), Some(text.as_str()), "{name}");
        assert_eq!(stage.slot().text("Home.keycopy"), Some(text.as_str()), "{name}");
    }
}

#[test]
fn a_changed_key_takes_its_own_place_and_no_other() {
    let [(_, home), (_, shed)] = &recorded()[..2] else { panic!("there are more formats") };
    let mut stage = stage(&[("Home.keycopy", home), ("Shed.keycopy", shed)]);
    press(&mut stage, OPEN);
    // It is a KW1 with 2-5-7-5-4.
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("shed");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    press(&mut stage, &[Key::Back]);
    let changed = home.replace("2-5-7-5-4", "3-5-7-5-4");
    // The name that is offered is the one that it has.
    press(&mut stage, &[Key::Ok]);
    stage.type_text("home");
    assert_eq!(names(&stage), ["Shed.keycopy", "home.keycopy"]);
    assert_eq!(stage.slot().text("home.keycopy"), Some(changed.as_str()));
    assert_eq!(stage.slot().text("Shed.keycopy"), Some(shed.as_str()));
}

#[test]
fn a_full_card_loses_neither_the_file_nor_the_key() {
    let (_, home) = &recorded()[0];
    let mut stage = stage(&[("Home.keycopy", home)]);
    press(&mut stage, OPEN);
    press(&mut stage, &[Key::Down]);
    stage.change_slot(|slot| slot.room = Some(20));
    press(&mut stage, &[Key::Ok]);
    stage.type_text("Home");
    assert_eq!(stage.slot().text("Home.keycopy"), Some(home.as_str()));

    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[Key::Back, Key::Ok]);
    stage.type_text("Home");
    assert_eq!(stage.slot().text("Home.keycopy"), Some(home.replace("2-5-7-5-4", "3-5-7-5-4").as_str()));
}

#[test]
fn back_asks_before_a_measured_key_is_lost() {
    let mut stage = stage(&[]);
    // American AM7, whose second cut gets one depth.
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Right, Key::Down, Key::Back]);
    // The first answer goes on, and the second one saves.
    press(&mut stage, &[Key::Ok, Key::Down, Key::Back, Key::Down, Key::Ok]);
    stage.type_text("Locker");
    let saved = stage.slot().text("Locker.keycopy").expect("it is saved");
    assert!(saved.ends_with("Bitting Pattern: 1-3-1-1-1-1\n"), "{saved}");
    // Nothing to lose is nothing to ask.
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok, Key::Ok, Key::Back, Key::Back]);
    assert!(stage.has_left());
}

#[test]
fn held_upright_the_arrows_go_along_the_key_as_well() {
    let mut stage = Stage::<KeyCopier>::new(slot(&[]), Language::English, Turn::Portrait);
    // Down is the next cut, and Left goes into the metal.
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Down, Key::Left, Key::Left, Key::Right, Key::Ok]);
    stage.type_text("Locker");
    let saved = stage.slot().text("Locker.keycopy").expect("it is saved");
    assert!(saved.ends_with("Bitting Pattern: 1-2-1-1-1-1\n"), "{saved}");
}

#[test]
fn a_file_from_elsewhere_stays_there_and_a_copy_comes_to_the_app() {
    let (_, home) = &recorded()[0];
    let mut slot = slot(&[]);
    slot.choose("/ext/Home.keycopy", home.as_bytes());
    let mut stage = Stage::<KeyCopier>::with_file(slot, "/ext/Home.keycopy", Language::English, Turn::Landscape);
    press(&mut stage, &[Key::Ok]);
    stage.type_text("Home");
    assert_eq!(stage.slot().text("Home.keycopy"), Some(home.as_str()));
}
