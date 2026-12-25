// SPDX-License-Identifier: GPL-3.0-only

//! The same cards for our reader and for Momentum's, by the file that each one saves.

mod common;

use common::{NUMBER, Script, case, chip, read, save_again};
use oxiflipper_golden::Case;
use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::air::Harm;

fn lines(file: &str) -> Vec<&str> {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).collect()
}

/// Our file of a card that Momentum has read too.
fn our_file(case: &Case) -> String {
    let mut card = chip(NUMBER, Script::of(case));
    let ours = read(&mut [&mut card], &mut [0; 4096], 5000, |_| Harm::None);
    assert_eq!(ours.result, Some(Ok(())), "{}", case.name());
    let ours = ours.file.expect("it was read");
    assert_eq!(save_again(ours.as_bytes(), &mut [0; 4096]), Ok(ours.clone()), "{}, opened again", case.name());
    ours
}

/// Our file against Momentum's: `+` is a line that only ours has, and `-` one that only Momentum's has.
fn differences(name: &str) -> Vec<String> {
    let case = case(name);
    let ours = our_file(&case);
    let theirs = String::from_utf8(case.quoted("saved")).expect("it is text");
    let (ours, theirs) = (lines(&ours), lines(&theirs));
    let only = |sign: char, these: &[&str], those: &[&str]| {
        let only: Vec<String> =
            these.iter().filter(|line| !those.contains(line)).map(|line| format!("{sign}{line}")).collect();
        only
    };
    [only('+', &ours, &theirs), only('-', &theirs, &ours)].concat()
}

#[test]
fn both_readers_save_the_same() {
    for name in ["a long file", "the first generation", "a locked list", "locked settings"] {
        assert_eq!(differences(name), [""; 0], "{name}");
    }
}

/// Momentum takes the first byte of the second rights for how many there are, so it never sees that anyone may read.
#[test]
fn a_second_set_of_rights_counts() {
    let data: String = (0x80..0xA0).map(|byte| format!(" {byte:02X}")).collect();
    let expected = [
        "+Application 010203 File 7 Access Rights: 30 12 00 E0".to_owned(),
        format!("+Application 010203 File 7:{data}"),
        "-Application 010203 File 7 Access Rights: 30 12 01 00".to_owned(),
    ];
    assert_eq!(differences("two applications"), expected);
}

/// Momentum asks for as many records as one of them has bytes. The card has not that many and refuses, and Momentum is left
/// without any of it.
#[test]
fn records_are_read() {
    let case = case("records");
    assert_eq!((case.get("found"), case.get("success")), ("true", "false"));
    let ours = our_file(&case);
    let data = |file: &str| {
        let line = ours.lines().find_map(|line| line.strip_prefix(file)).expect("it has data");
        line.to_owned()
    };
    assert_eq!(data("Application 112233 File 1: "), "10 11 12 13 14 15 16 17 18 19 1A 1B");
    let cyclic = data("Application 112233 File 2: ");
    assert!(cyclic.starts_with("30 31 32 ") && cyclic.ends_with(" CD CE CF"));
    assert_eq!(cyclic.split(' ').count(), 160);
}

#[test]
fn an_application_that_does_not_open_says_why() {
    assert_eq!(differences("an application that does not open"), ["+Application 112233 Not Read: 5A A0"]);
}

#[test]
fn another_card_is_no_desfire() {
    for name in ["another card with version numbers", "no DESFire"] {
        let case = case(name);
        assert_eq!((case.get("found"), case.get("success")), ("false", "false"));
        let mut card = chip(NUMBER, Script::of(&case));
        let ours = read(&mut [&mut card], &mut [0; 256], 5000, |_| Harm::None);
        assert_eq!((ours.result, ours.file), (Some(Err(Trouble::OtherKind)), None), "{name}");
    }
}

/// Momentum throws away what it has. Its file has no way to say that something is missing, and ours does.
#[test]
fn what_came_before_the_card_left_stays() {
    let case = case("a card that leaves before the last file");
    assert_eq!(case.get("success"), "false");
    let script = Script::of(&case);
    let has_left = script.has_left.clone();
    let mut card = chip(NUMBER, script);
    let ours = read(&mut [&mut card], &mut [0; 1024], 5000, |_| if has_left.get() { Harm::Lose } else { Harm::None });
    assert_eq!(ours.result, Some(Err(Trouble::Gone)));
    assert!(!ours.is_whole);
    let file = ours.file.expect("most of it was read");
    assert!(file.contains("File 1: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F\n"));
    assert!(file.ends_with("File 2 Size: 16\nApplication 112233 File 2 Not Read: BD 00\n"), "{file}");
    assert_eq!(save_again(file.as_bytes(), &mut [0; 1024]), Ok(file));
}
