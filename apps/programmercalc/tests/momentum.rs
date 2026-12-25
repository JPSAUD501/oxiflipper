// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_keypad::Base;
use oxiflipper_kit::{Card, Language};
use oxiflipper_programmercalc::{BITS, ProgrammerCalc};
use oxiflipper_stage::{Slot, Stage};

fn base(short: &str) -> Base {
    Base::ALL.into_iter().find(|base| base.short() == short).expect("one of the three")
}

#[test]
fn a_number_is_the_same_in_every_base() {
    let mut given_up = 0;
    for case in oxiflipper_golden::open("apps/programmercalc").cases() {
        let (from, to) = case.get("bases").split_once(' ').expect("two of them");
        let mut typed = case.get("typed").chars().map(|digit| digit.to_digit(16).expect("a digit") as u8);
        let value = typed.try_fold(0, |value, digit| base(from).push(value, digit, BITS)).expect("it fits");
        assert_eq!(Some(value), base(from).read(case.get("typed"), BITS));
        // It says that it takes 64 bits, and gives up on a binary number of more than 35, or a hexadecimal one of more
        // than eight digits.
        if case.get("shows") == "Error" {
            assert!(to == "BIN" && value >= 1 << 32, "{case:?}");
            given_up += 1;
            continue;
        }
        let ours = base(to).text(value).as_str().replace(' ', "");
        let theirs = case.get("shows").trim_start_matches('0');
        assert_eq!(ours, if theirs.is_empty() { "0" } else { theirs }, "{case:?}");
    }
    assert!(given_up > 0);
}

#[test]
fn another_base_keeps_the_number_and_so_does_the_card() {
    let mut stage: Stage<ProgrammerCalc> = Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    // 77, and then to the key with the base.
    [Key::Ok, Key::Ok, Key::Down, Key::Ok].iter().for_each(|key| stage.press(*key));
    stage.press(Key::Back);
    assert!(stage.has_left());
    let last = "Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: HEX 4D\n";
    assert_eq!(stage.slot().text("last.txt"), Some(last));
}
