// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

use super::MorseCode;

fn stage() -> Stage<MorseCode> {
    Stage::new(Slot::new(Card::Out), Language::English, Turn::Landscape)
}

/// Keys this with dots of 150 ms and pauses as the code has them: "/" is between two words.
fn key(stage: &mut Stage<MorseCode>, code: &str) {
    for word in code.split(" / ") {
        for letter in word.split(' ') {
            for sign in letter.chars() {
                stage.down(Key::Ok);
                stage.wait(if sign == '-' { 450 } else { 150 });
                stage.up(Key::Ok);
                stage.wait(150);
            }
            stage.wait(300);
        }
        stage.wait(600);
    }
}

fn text(stage: &Stage<MorseCode>) -> String {
    stage.app().text.as_str().trim_end().to_owned()
}

/// The code is that of the ITU, and Momentum's app has the same 36.
#[test]
fn what_is_keyed_as_the_code_says_is_read() {
    let mut stage = stage();
    key(&mut stage, "- .... . / --.- ..- .. -.-. -.- / -... .-. --- .-- -. / ..-. --- -..-");
    key(&mut stage, ".--- ..- -- .--. ... / --- ...- . .-. / .-.. .- --.. -.-- / -.. --- --.");
    assert_eq!(text(&stage), "THE QUICK BROWN FOX JUMPS OVER LAZY DOG");
    key(&mut stage, ".---- ..--- ...-- ....- ..... -.... --... ---.. ----. -----");
    assert_eq!(text(&stage), "THE QUICK BROWN FOX JUMPS OVER LAZY DOG 1234567890");
}

#[test]
fn what_is_no_letter_is_said_and_costs_nothing() {
    let mut stage = stage();
    key(&mut stage, "... ..-- ...");
    assert_eq!(text(&stage), "SS");
    // The panel takes the finger off the key, and what was written stays.
    stage.hold(Key::Back, 600);
    stage.press(Key::Back);
    assert_eq!(text(&stage), "SS");
    // Erase the last one.
    [Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(text(&stage), "S");
}

#[test]
fn a_long_text_loses_its_oldest_letters() {
    let mut stage = stage();
    let code = ["."; 60].join(" ");
    key(&mut stage, &format!("- {code} --- --- --- ---"));
    // With the space after the last word there are 64.
    assert_eq!(text(&stage), format!("{}OOOO", "E".repeat(59)));
}
