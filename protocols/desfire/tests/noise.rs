// SPDX-License-Identifier: GPL-3.0-only

//! Cards in bad air, that leave, that are not alone, and that say anything at all.

mod common;

use common::{NUMBER, Read, Script, case, chip, read, save_again};
use oxiflipper_nfc::air::Harm;
use oxiflipper_nfc::blocks::{Application, Message, Work};
use oxiflipper_nfc::{Frame, a};
use proptest::prelude::*;

const ROOM: usize = 4096;
const NAMES: [&str; 3] = ["two applications", "a long file", "records"];

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..2100_usize).prop_map(Harm::Flip)]
}

fn harms() -> impl Strategy<Value = Vec<Harm>> {
    prop::collection::vec(prop_oneof![5 => Just(Harm::None), 1 => harm()], 0..400)
}

fn one_by_one(harms: Vec<Harm>) -> impl FnMut(&Frame) -> Harm {
    let mut harms = harms.into_iter();
    move |_| harms.next().unwrap_or(Harm::None)
}

fn whole(name: &str) -> String {
    let mut card = chip(NUMBER, Script::of(&case(name)));
    read(&mut [&mut card], &mut [0; ROOM], 5000, |_| Harm::None).file.expect("nothing is in the way")
}

/// Whether a reading has nothing that is not in the whole one, and says what it does not have.
fn check(name: &str, read: &Read, room: usize) -> Result<(), TestCaseError> {
    let Some(file) = &read.file else {
        prop_assert!(!read.is_whole);
        return Ok(());
    };
    prop_assert_eq!(save_again(file.as_bytes(), &mut vec![0; room]), Ok(file.clone()));
    let whole = whole(name);
    // The ATQA is the one thing that a card says without a checksum.
    let file = &file
        .lines()
        .map(|line| if line.starts_with("ATQA: ") { "ATQA: 03 44\n".to_owned() } else { format!("{line}\n") })
        .collect::<String>();
    if read.is_whole {
        prop_assert_eq!(file, &whole);
        return Ok(());
    }
    // An application whose settings are not here has zeros in their place, and a line that says so.
    let unknown: Vec<&str> = file
        .lines()
        .filter_map(|line| line.split_once(" Not Read: "))
        .filter(|(_, why)| why.starts_with("5A") || why.starts_with("45"))
        .map(|(scope, _)| scope)
        .collect();
    prop_assert!(file.contains("Not Read"), "{}", file);
    for line in file.lines().filter(|line| !line.contains("Not Read")) {
        let line = line.replacen(" Part: ", ": ", 1);
        let is_known = whole.lines().any(|other| other.starts_with(&line));
        prop_assert!(is_known || unknown.iter().any(|scope| line.starts_with(scope)), "{}", line);
    }
    Ok(())
}

/// Says the same to every command, bytes that were made up.
struct Anything(Vec<Vec<u8>>, usize);

impl Application for Anything {
    fn chosen(&mut self) {}

    fn command(&mut self, _: &[u8], answer: &mut Message) -> Work {
        answer.extend(&self.0[self.1 % self.0.len()]);
        self.1 += 1;
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn bad_air_makes_nothing_up(name in prop::sample::select(&NAMES), harms in harms()) {
        let mut card = chip(NUMBER, Script::of(&case(name)));
        let read = read(&mut [&mut card], &mut [0; ROOM], 20_000, one_by_one(harms));
        check(name, &read, ROOM)?;
    }

    #[test]
    fn a_card_can_leave_at_any_moment(name in prop::sample::select(&NAMES), stay in 0..200_usize, harms in harms()) {
        let mut card = chip(NUMBER, Script::of(&case(name)));
        let read = read(&mut [&mut card], &mut [0; ROOM], stay, one_by_one(harms));
        check(name, &read, ROOM)?;
    }

    #[test]
    fn a_card_that_does_not_fit_says_so(name in prop::sample::select(&NAMES), room in 0..2500_usize) {
        let mut card = chip(NUMBER, Script::of(&case(name)));
        let read = read(&mut [&mut card], &mut vec![0; room], 20_000, |_| Harm::None);
        check(name, &read, room)?;
        prop_assert!(read.is_whole || read.file.is_none_or(|file| file.contains(" FF\n")));
    }

    /// The parts of two cards never become one.
    #[test]
    fn two_cards_stay_two(last: u8, harms in harms()) {
        let other = a::Identity { uid: a::Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, last]), ..NUMBER };
        prop_assume!(other != NUMBER);
        let mut first = chip(NUMBER, Script::of(&case(NAMES[0])));
        let mut second = chip(other, Script::of(&case(NAMES[2])));
        let mut read = read(&mut [&mut first, &mut second], &mut [0; ROOM], 20_000, one_by_one(harms));
        let theirs = format!("\nUID: 04 11 22 33 44 55 {last:02X}\n");
        let is_second = read.file.as_ref().is_some_and(|file| file.contains(&theirs));
        read.file = read.file.map(|file| file.replace(&theirs, "\nUID: 04 11 22 33 44 55 80\n"));
        check(NAMES[if is_second { 2 } else { 0 }], &read, ROOM)?;
    }

    #[test]
    fn whatever_a_card_says_ends(
        answers in prop::collection::vec(
            (prop::sample::select(&[0x00, 0x00, 0x00, 0xAF, 0xAE, 0x1C]), prop::collection::vec(any::<u8>(), 0..64)),
            1..40,
        ),
        room in 0..3000_usize,
    ) {
        // The version is good, so that it goes on.
        let version = [vec![0], [4, 1, 1, 1, 0, 0x18, 5].repeat(4)].concat();
        let answers = answers.into_iter().map(|(status, data)| [vec![status], data].concat());
        let mut card = chip(NUMBER, Anything([version].into_iter().chain(answers).collect(), 0));
        let mut room = vec![0; room];
        let read = read(&mut [&mut card], &mut room, 1_000_000, |_| Harm::None);
        prop_assert!(read.result.is_some());
        if let Some(file) = read.file {
            let mut room = vec![0; room.len()];
            prop_assert_eq!(save_again(file.as_bytes(), &mut room), Ok(file.clone()));
        }
    }
}
