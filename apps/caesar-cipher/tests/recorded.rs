// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_caesar_cipher::{LETTERS, shift};
use oxiflipper_golden::unquote;

#[test]
fn each_shift_is_the_one_of_momentum() {
    for case in oxiflipper_golden::open("apps/caesar").cases() {
        let text = String::from_utf8(case.quoted("text")).expect("a text");
        let theirs: Vec<String> =
            case.all("shifted").map(|line| String::from_utf8(unquote(line)).expect("a text")).collect();
        let ours: Vec<String> = (1..LETTERS).map(|by| shift(&text, by).as_str().to_owned()).collect();
        assert_eq!(ours, theirs, "{}", case.name());
    }
}
