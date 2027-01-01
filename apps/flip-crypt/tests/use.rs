// SPDX-License-Identifier: GPL-3.0-only

//! What a person can lose, by the keys that they press.

use oxiflipper_design::{Key, Turn};
use oxiflipper_flip_crypt::FlipCrypt;
use oxiflipper_kit::{
    Card, Language, Trouble,
    nfc::{Checksum, Frame},
};
use oxiflipper_ndef::{Area, Meaning};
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
    press(&mut stage, &[Key::Down, Key::Ok]);
    let part = "a".repeat(64);
    stage.type_text(&part);
    for _ in 1..40 {
        // From the action to what writes more.
        press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
        stage.type_text(&part);
    }
    // It is full now. One more is refused, with the rest still there.
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    stage.type_text("b");
    press(&mut stage, &[Key::Back, Key::Ok]);
    save(&mut stage, "Long");
    assert_eq!(stage.slot().text("Long.txt"), Some("d".repeat(2560).as_str()));
}

#[test]
fn one_part_of_a_long_text_is_changed() {
    let line = "It was a dark and stormy night, and the rain fell in torrents";
    let mut stage = stage(&[("Night.txt", &format!("{line}\n\n{line}, but not for long"))]);
    press(&mut stage, &[Key::Ok, Key::Down, Key::Down, Key::Ok, Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    // The text, and the second of its parts.
    press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Ok]);
    stage.type_text("The end,");
    // To what writes more, which begins at the last word.
    press(&mut stage, &[Key::Back, Key::Up, Key::Up, Key::Ok]);
    stage.type_text("long. Good night");
    press(&mut stage, &[Key::Ok]);
    save(&mut stage, "Secret");
    let secret = format!("{line}\n\nThe end, but not for long. Good night");
    let secret: String = secret
        .chars()
        .map(|letter| match letter {
            'a'..='z' => (b'a' + b'z' - letter as u8) as char,
            'A'..='Z' => (b'A' + b'Z' - letter as u8) as char,
            letter => letter,
        })
        .collect();
    assert_eq!(stage.slot().text("Secret.txt"), Some(secret.as_str()));
}

#[test]
fn a_file_that_does_not_open_leaves_the_text() {
    let mut stage = stage(&[]);
    stage.change_slot(|slot| slot.put("Photo.txt", &[0xFF, 0xD8, 0xFF]));
    press(&mut stage, CAESAR);
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("Attack");
    // The app asks first whether to lose the text.
    press(&mut stage, &[Key::Up, Key::Ok, Key::Down, Key::Ok, Key::Ok, Key::Back, Key::Ok]);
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

/// From the first screen to the text of this method, which has no key, or already has one.
fn open(stage: &mut Stage<FlipCrypt>, group: usize, method: usize) {
    (0..group).for_each(|_| stage.press(Key::Down));
    stage.press(Key::Ok);
    (0..method).for_each(|_| stage.press(Key::Down));
    press(stage, &[Key::Ok, Key::Ok]);
}

/// As many times as it takes to get out of the app, or to its question.
fn leave(stage: &mut Stage<FlipCrypt>) -> bool {
    press(stage, &[Key::Back; 8]);
    stage.has_left()
}

#[test]
fn a_text_that_was_typed_is_not_lost_without_a_question() {
    // What was saved gives it back only after Atbash. Of the others the text is not in the file.
    let cases = [(0, 2, "Attack", true), (1, 0, "Attack", false), (0, 7, "Attack", false), (0, 3, "Attack", false)];
    for (group, method, text, is_kept) in cases {
        let mut stage = stage(&[]);
        open(&mut stage, group, method);
        stage.press(Key::Ok);
        stage.type_text(text);
        stage.press(Key::Ok);
        save(&mut stage, "Result");
        // Message, options, result, what it needs, method, list, home.
        press(&mut stage, &[Key::Back; 7]);
        assert_eq!(stage.has_left(), is_kept, "{group} {method}");
    }
}

#[test]
fn a_result_that_was_saved_goes_on_without_a_question() {
    let mut stage = stage(&[]);
    open(&mut stage, 0, 2);
    stage.press(Key::Ok);
    stage.type_text("Attack");
    stage.press(Key::Ok);
    save(&mut stage, "Secret");
    press(&mut stage, &[Key::Ok, Key::Up, Key::Ok]);
    assert!(leave(&mut stage));
}

#[test]
fn nothing_takes_the_place_of_a_typed_text_without_a_question() {
    let mut stage = stage(&[("Letter.txt", "Zggzxp")]);
    open(&mut stage, 1, 3);
    stage.press(Key::Ok);
    stage.type_text("Attack");
    // The hash goes on. The first answer keeps the text, and the options are there again.
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Up, Key::Ok, Key::Ok, Key::Back, Key::Back]);
    // A file takes its place.
    press(&mut stage, &[Key::Up, Key::Ok, Key::Ok, Key::Down, Key::Ok]);
    save(&mut stage, "Sum");
    // MD5 of "Attack", from another program.
    assert_eq!(stage.slot().text("Sum.txt"), Some("dcfafcb4323b102c7e204555d313ba0a"));
}

#[test]
fn a_long_secret_opens_again() {
    // AES, Bacon, RC4, and the three encodings.
    for (group, method) in [(0, 0), (0, 3), (0, 10), (2, 0), (2, 1), (2, 2)] {
        let text = "ATTACKATDAWNHIDE".repeat(32);
        let mut stage = stage(&[("A.txt", &text)]);
        open(&mut stage, group, method);
        if group == 0 && method != 3 {
            stage.press(Key::Ok);
            stage.type_text("Sixteen letters!");
            stage.press(Key::Down);
        } else {
            stage.press(Key::Down);
        }
        press(&mut stage, &[Key::Ok, Key::Ok, Key::Ok]);
        save(&mut stage, "Secret");
        // To the first screen, and the way back with the file. The key is still there.
        press(&mut stage, &[Key::Back; 4]);
        press(&mut stage, &[Key::Down, Key::Ok, Key::Up, Key::Ok, Key::Down, Key::Ok, Key::Ok]);
        save(&mut stage, "Text");
        assert_eq!(stage.slot().text("Text.txt"), Some(text.as_str()), "{group} {method}");
    }
}

/// The options of what Atbash makes of a text of this length.
fn atbash(length: usize) -> Stage<FlipCrypt> {
    let mut stage = stage(&[("A.txt", &"a".repeat(length))]);
    open(&mut stage, 0, 2);
    press(&mut stage, &[Key::Down, Key::Ok, Key::Ok, Key::Ok, Key::Ok]);
    stage
}

/// All the pages of the tag that the device is, as a phone reads them.
fn read_tag(stage: &mut Stage<FlipCrypt>) -> Vec<u8> {
    let mut memory = Vec::new();
    loop {
        let mut question = Frame::new();
        question.extend(&[0x30, (memory.len() / 4) as u8]);
        question.push_checksum(Checksum::A);
        let answer = stage.reader_says(&question).expect("it answers each time");
        let Some((pages, _)) = answer.bytes().split_first_chunk::<16>() else { return memory };
        memory.extend(pages);
    }
}

#[test]
fn a_phone_reads_the_whole_result() {
    // Around where the length of a message, of a record and of the smaller tags have no more room, and the longest one.
    for length in [1, 129, 130, 240, 241, 247, 248, 255, 256, 481, 482, 489, 490, 857] {
        let mut stage = atbash(length);
        press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
        let tag = stage.reader_chooses().expect("it is a tag");
        assert_eq!(tag.uid.bytes().len(), 7);
        let memory = read_tag(&mut stage);
        let tag = |at: usize| memory.get(at).copied();
        let area = Area::type_2(&tag).expect("it is made for a message");
        let message = area.messages().next().expect("there is one");
        let record = message.records().next().expect("it has a record");
        let Meaning::Text { text, .. } = record.meaning() else { panic!("it is no text") };
        assert_eq!(text.letters().collect::<String>(), "z".repeat(length));

        // Back ends the tag, and the options are there again.
        press(&mut stage, &[Key::Back, Key::Up, Key::Up, Key::Ok]);
        stage.type_text("Kept");
        assert!(stage.slot().text("Kept.txt").is_some());
    }
}

#[test]
fn a_result_that_no_tag_holds_does_not_go_out() {
    let mut stage = atbash(858);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    assert!(stage.done().is_empty());
}
