// SPDX-License-Identifier: GPL-3.0-only

//! Cards in bad air, that leave, that are not alone, and that say anything at all.

mod common;

use std::collections::BTreeMap;

use common::{NUMBER, Read, Script, case, chip, read, save_again};
use oxiflipper_nfc::air::Harm;
use oxiflipper_nfc::blocks::{Application, Message, Work};
use oxiflipper_nfc::file::NO_ROOM;
use oxiflipper_nfc::{Frame, a};
use proptest::prelude::*;

const ROOM: usize = 4096;
const NAMES: [&str; 3] = ["two applications", "a long file", "records"];
/// Everything that is asked after the version.
const QUESTIONS: [u8; 10] = [0x6E, 0x45, 0x64, 0x6A, 0x5A, 0x6F, 0xF5, 0xBD, 0x6C, 0xBB];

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

/// Whether a file opens again, says the same then, and says nothing twice.
fn check_file(file: &str, room: usize) -> Result<(), TestCaseError> {
    prop_assert_eq!(save_again(file.as_bytes(), &mut vec![0; room]), Ok(file.to_owned()));
    let keys = file.lines().filter_map(|line| line.split_once(": ")).map(|(key, _)| key);
    let mut keys: Vec<&str> = keys.filter(|key| !key.ends_with("Not Read")).collect();
    let count = keys.len();
    keys.sort_unstable();
    keys.dedup();
    prop_assert_eq!(keys.len(), count, "{}", file);
    Ok(())
}

/// Whether a reading has nothing that is not in the whole one, and says what it does not have.
fn check(name: &str, read: &Read, room: usize) -> Result<(), TestCaseError> {
    let Some(file) = &read.file else {
        prop_assert!(!read.is_whole);
        return Ok(());
    };
    check_file(file, room)?;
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
    for line in file.lines().filter(|line| !line.contains("Not Read") && !line.ends_with(NO_ROOM)) {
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

/// A card that has something else to say to some commands, or nothing.
struct Stubborn {
    card: Script,
    says: BTreeMap<u8, Option<Vec<u8>>>,
}

impl Application for Stubborn {
    fn chosen(&mut self) {
        self.card.chosen();
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        match self.says.get(&command[0]) {
            Some(Some(says)) => {
                answer.extend(says);
                Work::Done
            }
            Some(None) => Work::Silence,
            None => self.card.command(command, answer),
        }
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        self.card.resume(answer)
    }
}

/// It refuses, or it has nothing there or too much, or it is silent.
fn stubborn() -> impl Strategy<Value = BTreeMap<u8, Option<Vec<u8>>>> {
    let command = prop::sample::select(&QUESTIONS);
    let refuses = prop::sample::select(&[0xAE, 0x9D, 0x1C]).prop_map(|status| Some(vec![status]));
    let gives = (0..100_usize).prop_map(|count| Some(vec![0; count + 1]));
    let says = prop_oneof![3 => refuses, 1 => Just(Some(vec![0])), 1 => gives, 1 => Just(None)];
    prop::collection::btree_map(command, says, 0..5)
}

#[test]
fn an_answer_that_never_comes_is_missed() {
    for (name, question) in NAMES.into_iter().flat_map(|name| QUESTIONS.map(|question| (name, question))) {
        let case = case(name);
        if !case.all("says").any(|line| line.starts_with(&format!("{question:02X}"))) {
            continue;
        }
        let mut card = chip(NUMBER, Stubborn { card: Script::of(&case), says: [(question, None)].into() });
        let read = read(&mut [&mut card], &mut [0; ROOM], 20_000, |_| Harm::None);
        assert!(!read.is_whole, "{name}, {question:02X}");
        check(name, &read, ROOM).expect("the rest is as it was");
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

    /// Whatever a card does not give, the file of it opens again and says the same.
    #[test]
    fn a_stubborn_card_is_saved(
        name in prop::sample::select(&NAMES),
        says in stubborn(),
        room in prop_oneof![Just(ROOM), 50..600_usize],
    ) {
        let mut card = chip(NUMBER, Stubborn { card: Script::of(&case(name)), says });
        let read = read(&mut [&mut card], &mut vec![0; room], 20_000, |_| Harm::None);
        prop_assert!(read.result.is_some());
        let file = read.file.expect("it says its version");
        check_file(&file, room)?;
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
            check_file(&file, room.len())?;
        }
    }
}
