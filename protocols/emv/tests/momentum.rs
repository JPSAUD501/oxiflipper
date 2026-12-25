// SPDX-License-Identifier: GPL-3.0-only

//! The same made-up cards for our reader and for Momentum's, by the file that each one saves.

mod common;

use common::{NUMBER, Script, case, chip, read, save_again};
use oxiflipper_emv::Reading;
use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::air::Harm;

fn lines(file: &str) -> Vec<&str> {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).collect()
}

/// Our file against Momentum's: `+` is a line that only ours has, and `-` one that only Momentum's has.
fn differences(name: &str) -> Vec<String> {
    let case = case(name);
    let mut card = chip(NUMBER, Script::of(&case));
    let ours = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
    assert_eq!(ours.result, Some(Ok(())), "{name}");
    assert!(ours.card.is_whole());
    let ours = ours.file.expect("it was found");
    assert_eq!(save_again(&ours), Ok(ours.clone()), "{name}, opened again");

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
    assert_eq!(differences("two applications, the second one first"), [""; 0]);
}

/// Momentum ends a name at the first space, writes four bytes where the tries of the PIN are one, and saves no payment.
#[test]
fn a_card_with_everything() {
    let expected = [
        "+Cardholder name: SOMEBODY/MADE UP",
        "+PIN try counter: 3",
        "+Transaction counter: 259",
        "+Last online transaction counter: 258",
        "+Transaction 1: 01 03 00 00 00 01 23 45 09 86 00 76 26 12 24 18 30 59",
        "+Transaction 2: 01 02 00 00 00 00 05 00 09 86 00 76 26 12 23 09 15 00",
        "-Cardholder name: SOMEBODY/MADE",
        "-PIN try counter: 16973827",
    ];
    assert_eq!(differences("one application with payments"), expected);
}

/// The card says which application comes first. Momentum takes the last one of the list.
#[test]
fn the_card_says_which_application_comes_first() {
    let expected = [
        "+Application label: FIRST",
        "+PAN: 99 99 99 00 00 00 00 12",
        "+AID: A0 00 00 00 03 10 10",
        "+Expiration year: 31",
        "+Expiration month: 12",
        "-Application label: SECOND",
        "-PAN: 88 88 88 00 00 00 00 19",
        "-AID: A0 00 00 00 04 10 10",
        "-Expiration year: 30",
        "-Expiration month: 06",
    ];
    assert_eq!(differences("two applications, the first one first"), expected);
}

#[test]
fn whoever_wants_the_other_application_gets_what_momentum_gets() {
    let case = case("two applications, the first one first");
    let mut card = chip(NUMBER, Script::of(&case));
    let first = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None).card;
    let second = first.applications().nth(1).expect("there are two");
    let ours = read(Reading::of(second), &mut [&mut card], 5000, |_| Harm::None).file.expect("it was found");
    let theirs = String::from_utf8(case.quoted("saved")).expect("it is text");
    assert_eq!(lines(&ours), lines(&theirs));
}

#[test]
fn what_momentum_leaves_out() {
    let profile = ["+Application interchange profile: 00 40", "-Application interchange profile: 00 00"];
    assert_eq!(differences("an answer without tags"), profile);

    let expected = [
        "+PAN length: 8",
        "+PAN: 99 99 99 00 00 00 00 1F",
        "+Expiration year: 31",
        "+Expiration month: 12",
        "-PAN length: 0",
        "-PAN: ",
        "-Expiration year: 00",
        "-Expiration month: 00",
    ];
    assert_eq!(differences("a number with 15 digits"), expected);
}

/// Momentum says that it is all there, and saves the half of it.
#[test]
fn a_card_that_leaves_is_no_whole_card() {
    let case = case("a card that leaves");
    assert_eq!(case.get("success"), "true");
    let script = Script::of(&case);
    let has_left = script.has_left.clone();
    let mut card = chip(NUMBER, script);
    let harm = |_: &_| if has_left.get() { Harm::Lose } else { Harm::None };
    let ours = read(Reading::new(), &mut [&mut card], 5000, harm);
    assert_eq!(ours.result, Some(Err(Trouble::Gone)));
    assert!(!ours.card.is_whole());
    let file = ours.file.expect("it was found");
    let theirs = String::from_utf8(case.quoted("saved")).expect("it is text");
    assert_eq!(lines(&file), [lines(&theirs), vec!["Read to the end: false"]].concat());
    assert_eq!(save_again(&file), Ok(file));
}

#[test]
fn a_card_without_the_list_is_no_bank_card() {
    let case = case("a card without a list of applications");
    assert_eq!((case.get("found"), case.get("success")), ("false", "true"));
    let mut card = chip(NUMBER, Script::of(&case));
    let ours = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
    assert_eq!(ours.result, Some(Err(Trouble::OtherKind)));
}
