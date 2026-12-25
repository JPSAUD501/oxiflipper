// SPDX-License-Identifier: GPL-3.0-only

extern crate std;

use std::string::{String, ToString as _};
use std::vec::Vec;

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

use crate::{Screen, TextToSam};

fn open(text: &[u8]) -> Stage<TextToSam> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("message.txt", text);
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn speaks(stage: &Stage<TextToSam>) -> bool {
    assert_eq!(stage.is_sounding(), matches!(stage.app().screen, Screen::Speaking(_)));
    stage.is_sounding()
}

#[test]
fn the_file_is_that_of_momentum() {
    let mut old = Vec::from(*b"I am Sam\0. And more from before\0");
    old.resize(256, 0xA5);
    let mut stage = open(&old);
    assert_eq!(stage.app().text.as_str(), "I am Sam");
    // The row under the one that speaks.
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.type_text("Olá");
    let file = stage.slot().bytes("message.txt").expect("it is saved");
    assert_eq!(file.len(), 256);
    let text = String::from_utf8_lossy(file).trim_end_matches('\0').to_string();
    assert_eq!(text, stage.app().text.as_str());
    assert!(text.ends_with("Olá"));
}

#[test]
fn a_long_text_is_changed_in_parts() {
    let words: Vec<_> = (100..160).map(|number| number.to_string()).collect();
    let stage = open(words.join(" ").as_bytes());
    let whole = String::from(stage.app().text.as_str());
    assert_eq!(whole.len(), 60 * 4 - 1);
    let parts: Vec<_> = stage.app().text.parts().map(|part| String::from(&whole[part])).collect();
    assert!(parts.iter().all(|part| part.len() <= 64));
    assert_eq!(parts.join(" "), whole);

    let mut text = stage.app().text.clone();
    let part = text.parts().nth(1).expect("there are four");
    text.change(part, "no");
    assert_eq!(text.as_str(), whole.replace(&parts[1], "no"));
    // To its last letter, and not over it.
    while text.room_after() > 0 {
        text.add(&"o".repeat(text.room_after()));
    }
    assert!(text.as_str().len() >= 254);

    // One that is too long loses no half word.
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/Long.txt", "wonderful\r\n".repeat(30).as_bytes());
    let stage = Stage::<TextToSam>::with_file(slot, "/ext/Long.txt", Language::English, Turn::Landscape);
    assert_eq!(stage.app().text.as_str(), "wonderful ".repeat(25).trim_end());
}

#[test]
fn it_speaks_to_the_end_and_again() {
    let mut stage = open(b"Good morning. The gate is open. One two three");
    stage.press(Key::Ok);
    assert!(speaks(&stage));
    // Its mouth goes with what is heard.
    let mut mouths = [false; 4];
    while let Screen::Speaking(talk) = &stage.app().screen {
        mouths[usize::from(talk.mouth)] = true;
        stage.wait(20);
    }
    assert_eq!(mouths, [true; 4]);
    // The person sees that it is over.
    stage.wait(1_000);
    assert!(!speaks(&stage));
    let once = Vec::from(stage.samples());
    assert!(once.len() > 10_000);

    // One OK is enough to hear it again, another one stops it, and so does Back.
    stage.press(Key::Ok);
    assert!(speaks(&stage));
    stage.press(Key::Ok);
    assert!(!speaks(&stage));
    stage.press(Key::Ok);
    stage.press(Key::Back);
    assert!(!speaks(&stage) && !stage.has_left());
    assert!(once.starts_with(&stage.samples()[once.len()..once.len() + 5_000]));
}

#[test]
fn without_a_card_it_speaks_and_then_says_so() {
    let mut stage = Stage::<TextToSam>::new(Slot::new(Card::Out), Language::Portuguese, Turn::Portrait);
    stage.press(Key::Ok);
    stage.type_text("Um, dois, um, dois, um, dois");
    assert!(speaks(&stage));
    stage.wait(5_000);
    assert!(matches!(stage.app().screen, Screen::Problem(_)));
    // With one it is saved after all.
    stage.change_slot(|slot| *slot = Slot::new(Card::In(&[])));
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left() && stage.slot().text("message.txt").is_some_and(|text| text.starts_with("Um, dois")));
}
