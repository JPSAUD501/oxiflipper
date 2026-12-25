// SPDX-License-Identifier: GPL-3.0-only

//! What a person can lose, by the keys that they press.

use oxiflipper_design::{Key, Turn};
use oxiflipper_flip_crypt::FlipCrypt;
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

fn stage(files: &[(&str, &str)]) -> Stage<FlipCrypt> {
    let mut slot = Slot::new(Card::In(&[]));
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<FlipCrypt>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// To what Caesar needs to encrypt.
const CAESAR: &[Key] = &[Key::Ok, Key::Right, Key::Ok, Key::Ok];

/// Saves the result that is on the screen.
fn save(stage: &mut Stage<FlipCrypt>, name: &str) {
    press(stage, &[Key::Ok, Key::Ok]);
    stage.type_text(name);
}

#[test]
fn a_result_is_only_on_the_card_when_it_is_saved() {
    let mut stage = stage(&[("Secret.txt", "mine")]);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Attack at dawn");
    press(&mut stage, &[Key::Ok]);
    assert_eq!(stage.slot().names().count(), 1);

    save(&mut stage, "secret");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    press(&mut stage, &[Key::Ok]);
    assert_eq!(stage.slot().text("Secret.txt"), Some("mine"));
    let new: Vec<&str> = stage.slot().names().filter(|name| *name != "Secret.txt").collect();
    assert_eq!(new.len(), 1);
    assert_eq!(stage.slot().text(new[0]), Some("Dwwdfn dw gdzq"));
}

#[test]
fn a_result_is_still_there_when_the_card_does_not_take_it() {
    for trouble in [Trouble::Full, Trouble::NoCard, Trouble::Protected, Trouble::Damaged] {
        let mut stage = stage(&[]);
        press(&mut stage, CAESAR);
        press(&mut stage, &[Key::Down, Key::Ok]);
        stage.type_text("Attack at dawn");
        press(&mut stage, &[Key::Ok, Key::Ok, Key::Ok]);
        stage.change_slot(|slot| slot.trouble = Some(trouble));
        stage.type_text("Plan");
        assert_eq!(stage.slot().names().count(), 0);
        stage.change_slot(|slot| slot.trouble = None);
        // OK would go on from a file that was saved, and does nothing here.
        press(&mut stage, &[Key::Ok, Key::Back, Key::Ok]);
        stage.type_text("Plan");
        assert_eq!(stage.slot().text("Plan.txt"), Some("Dwwdfn dw gdzq"), "{trouble:?}");
    }
}

#[test]
fn a_result_goes_on_into_the_next_method() {
    let mut stage = stage(&[]);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Attack");
    // Its result is the text, and what undoes it is selected.
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Up, Key::Ok, Key::Ok, Key::Ok]);
    save(&mut stage, "Back");
    assert_eq!(stage.slot().text("Back.txt"), Some("Attack"));
}

#[test]
fn a_text_is_longer_than_the_keyboard() {
    let mut stage = stage(&[]);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    assert!(!stage.is_typing(), "that is the list of files");
    press(&mut stage, &[Key::Back, Key::Up, Key::Ok]);
    let part = "a".repeat(64);
    stage.type_text(&part);
    for _ in 1..8 {
        // From the action to what writes more.
        press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
        stage.type_text(&part);
    }
    // There are 512 now, and one more is refused, with the rest still there.
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    stage.type_text("b");
    press(&mut stage, &[Key::Back, Key::Ok]);
    save(&mut stage, "Long");
    assert_eq!(stage.slot().text("Long.txt"), Some("d".repeat(512).as_str()));
}

#[test]
fn a_file_that_does_not_open_leaves_the_text() {
    let mut stage = stage(&[]);
    stage.change_slot(|slot| slot.put("Photo.txt", &[0xFF, 0xD8, 0xFF]));
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Attack");
    press(&mut stage, &[Key::Up, Key::Ok, Key::Ok, Key::Back, Key::Ok]);
    save(&mut stage, "Kept");
    assert_eq!(stage.slot().text("Kept.txt"), Some("Dwwdfn"));
}

#[test]
fn a_file_from_elsewhere_is_the_text() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/Letter.txt", b"Attack");
    let mut stage = Stage::<FlipCrypt>::with_file(slot, "/ext/Letter.txt", Language::English, Turn::Landscape);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Ok]);
    save(&mut stage, "Secret");
    assert_eq!(stage.slot().text("Secret.txt"), Some("Dwwdfn"));
}

#[test]
fn a_text_that_was_typed_is_not_lost_without_a_question() {
    let mut stage = stage(&[]);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Attack");
    press(&mut stage, &[Key::Back; 4]);
    assert!(!stage.has_left());
    // The first answer keeps it.
    press(&mut stage, &[Key::Ok]);
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Ok]);
    save(&mut stage, "Secret");
    assert_eq!(stage.slot().text("Secret.txt"), Some("Dwwdfn"));
    // Now it is saved, so nothing is asked: message, options, result, what it needs, method, list, home.
    press(&mut stage, &[Key::Back; 7]);
    assert!(stage.has_left());
}
