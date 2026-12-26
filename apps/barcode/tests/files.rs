// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the files, by the keys that a person presses.

use oxiflipper_barcode::Barcode;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

const TYPES: &str = "# Types - UPC-A, EAN-8, EAN-13, CODE-39, CODE-128, Codabar\n";

/// As Momentum's app writes it.
fn file(kind: &str, data: &str) -> String {
    format!("Filetype: Barcode\nVersion: 1\n{TYPES}Type: {kind}\nData: {data}\n")
}

fn stage(files: &[(&str, &str)]) -> Stage<Barcode> {
    let mut slot = Slot::new(Card::In(&[]));
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<Barcode>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// Opens the first file in the editor.
const EDIT: &[Key] = &[Key::Down, Key::Ok, Key::Ok];

#[test]
fn a_new_one_never_takes_the_place_of_another() {
    let book = file("EAN-13", "9780306406157");
    let mut stage = stage(&[("Book.txt", &book)]);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    stage.type_text("book");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok]);
    stage.type_text("01234567890");
    press(&mut stage, &[Key::Down, Key::Ok]);

    assert_eq!(stage.slot().text("Book.txt"), Some(book.as_str()));
    let new: Vec<&str> = stage.slot().names().filter(|name| *name != "Book.txt").collect();
    assert_eq!(new.len(), 1);
    assert_eq!(stage.slot().text(new[0]), Some(file("UPC-A", "01234567890").as_str()));
}

#[test]
fn an_edited_one_keeps_its_data_when_the_card_is_full() {
    let book = file("EAN-13", "9780306406157");
    let mut stage = stage(&[("Book.txt", &book)]);
    press(&mut stage, EDIT);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Novel");
    stage.change_slot(|slot| slot.room = Some(20));
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().names().collect::<Vec<_>>(), ["Novel.txt"]);
    assert_eq!(stage.slot().text("Novel.txt"), Some(book.as_str()));

    // What was typed is still there, so with room it is only Save again.
    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[Key::Back, Key::Right, Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text("Novel.txt"), Some(file("CODE-39", "9780306406157").as_str()));
}

#[test]
fn one_in_a_folder_is_not_the_one_with_the_same_name_outside() {
    let book = file("EAN-13", "9780306406157");
    let mut stage = stage(&[("Book.txt", &book), ("shop/Book.txt", "Type: CODE-39\nData: *ABC*\n")]);
    // The folder is over the files.
    let edit = |stage: &mut Stage<Barcode>, before: &[Key]| {
        press(stage, before);
        press(stage, &[Key::Ok, Key::Ok, Key::Ok]);
    };
    edit(&mut stage, &[Key::Down]);
    press(&mut stage, &[Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text("Book.txt"), Some(book.as_str()));
    assert_eq!(stage.slot().text("shop/Book.txt"), Some(file("CODE-39", "*ABC*").as_str()));

    // A new name leaves it where it is, and nobody there has the name of the other.
    for name in ["Novel", "Book"] {
        edit(&mut stage, &[Key::Back]);
        press(&mut stage, &[Key::Down, Key::Ok]);
        stage.type_text(name);
        assert!(!stage.is_typing());
        press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
        assert_eq!(stage.slot().names().collect::<Vec<_>>(), ["Book.txt", &format!("shop/{name}.txt")]);
    }

    edit(&mut stage, &[Key::Back]);
    press(&mut stage, &[Key::Up, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().names().collect::<Vec<_>>(), ["Book.txt"]);
    assert_eq!(stage.slot().text("Book.txt"), Some(book.as_str()));
}

#[test]
fn a_file_is_only_deleted_after_the_question() {
    let mut stage = stage(&[("Book.txt", &file("EAN-13", "9780306406157"))]);
    press(&mut stage, EDIT);
    // The first answer keeps it.
    press(&mut stage, &[Key::Up, Key::Ok, Key::Ok]);
    assert_eq!(stage.slot().names().count(), 1);
    press(&mut stage, &[Key::Up, Key::Ok, Key::Down]);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Protected));
    press(&mut stage, &[Key::Ok, Key::Back]);
    stage.change_slot(|slot| slot.trouble = None);
    assert_eq!(stage.slot().names().count(), 1);
    press(&mut stage, &[Key::Up, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().names().count(), 0);
}

#[test]
fn what_the_table_on_the_card_says_is_what_is_shown() {
    let shown = |data: &str, tables: &[(&str, &str)]| {
        let mut stage = stage(&[("Box.txt", &file("CODE-128", data))]);
        stage.change_slot(|slot| tables.iter().for_each(|(name, text)| slot.put(name, text.as_bytes())));
        press(&mut stage, &[Key::Ok, Key::Ok]);
        stage
    };
    let table = "/ext/apps_assets/barcode_app/code128_encodings.txt";
    let same = "# A comment\r\n : 000\r\n:: 026\nH#: 003\n\nENCODINGS: 000\n026: 11100100110\n";
    assert!(shown("a: #", &[(table, same)]).draw() == shown("a: #", &[]).draw());
    // An i, which has the value 73, is given the bars of another.
    let other = shown("Box i", &[(table, "073: 10011010000\n")]);
    assert!(other.draw() != shown("Box i", &[]).draw());
    // The letter 127 is not in our table.
    assert!(shown("Box \u{7f}", &[(table, "\u{7f}: 095\n")]).draw() != shown("Box \u{7f}", &[]).draw());
}

#[test]
fn a_file_from_elsewhere_opens_and_back_closes_the_app() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/Book.txt", file("EAN-13", "9780306406157").as_bytes());
    let mut stage = Stage::<Barcode>::with_file(slot, "/ext/Book.txt", Language::English, Turn::Landscape);
    let from_folder = stage_of_folder();
    assert!(stage.draw() == from_folder.draw());
    stage.press(Key::Back);
    assert!(stage.has_left());
}

fn stage_of_folder() -> Stage<Barcode> {
    let mut stage = stage(&[("Book.txt", &file("EAN-13", "9780306406157"))]);
    press(&mut stage, &[Key::Ok, Key::Ok]);
    stage
}
