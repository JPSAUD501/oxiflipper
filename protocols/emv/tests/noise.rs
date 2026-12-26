// SPDX-License-Identifier: GPL-3.0-only

//! Cards in bad air, that leave, that are not alone, and that say anything at all.

mod common;

use common::{NUMBER, Read, Script, case, chip, read, save_again};
use oxiflipper_emv::Reading;
use oxiflipper_nfc::air::Harm;
use oxiflipper_nfc::blocks::{Application, Message, Work};
use oxiflipper_nfc::{Card, Frame, Reply, a};
use proptest::prelude::*;

const NAMES: [&str; 4] = [
    "one application with payments",
    "two applications, the first one first",
    "an answer without tags",
    "a number with 15 digits",
];

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..2100_usize).prop_map(Harm::Flip)]
}

fn harms() -> impl Strategy<Value = Vec<Harm>> {
    prop::collection::vec(prop_oneof![5 => Just(Harm::None), 1 => harm()], 0..200)
}

fn one_by_one(harms: Vec<Harm>) -> impl FnMut(&Frame) -> Harm {
    let mut harms = harms.into_iter();
    move |_| harms.next().unwrap_or(Harm::None)
}

/// Whether each thing of a reading is either what the card has or not there, and nothing is missing without a word.
fn check(name: &str, reading: &Read) -> Result<(), TestCaseError> {
    let mut card = chip(NUMBER, Script::of(&case(name)));
    let whole = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
    let (some, all) = (&reading.card, &whole.card);
    if let Some(file) = &reading.file {
        prop_assert_eq!(save_again(file), Ok(file.clone()));
    }
    prop_assert_eq!(
        some.is_whole(),
        reading.result == Some(Ok(())) && !reading.file.as_ref().is_some_and(|file| is_cut(file))
    );
    if some.is_whole() {
        // The ATQA is the one thing that a card says without a checksum.
        let own =
            |file: &Option<String>| file.as_ref().map(|file| file.split_once("SAK: ").map(|(_, own)| own.to_owned()));
        prop_assert_eq!(own(&reading.file), own(&whole.file));
        return Ok(());
    }
    // An application that did not open leaves its place to the next one, and that is another card.
    if some.application().map(|now| &now.id) != all.application().map(|now| &now.id) {
        return Ok(());
    }
    prop_assert!(some.number().is_none_or(|number| Some(number) == all.number()));
    prop_assert!(some.holder().is_empty() || some.holder() == all.holder());
    prop_assert!(some.expires().is_none_or(|date| Some(date) == all.expires()));
    prop_assert!(some.pin_tries().is_none_or(|tries| Some(tries) == all.pin_tries()));
    prop_assert!(some.counter().is_none_or(|counter| Some(counter) == all.counter()));
    prop_assert!(some.payments().iter().all(|payment| all.payments().contains(payment)));
    Ok(())
}

fn is_cut(file: &str) -> bool {
    file.ends_with("Read to the end: false\n")
}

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

/// Tags that mean something here.
const TAGS: [&[u8]; 16] = [
    &[0x50],
    &[0x57],
    &[0x5A],
    &[0x80],
    &[0x82],
    &[0x87],
    &[0x94],
    &[0x4F],
    &[0x9F, 0x36],
    &[0x9F, 0x38],
    &[0x9F, 0x4D],
    &[0x9F, 0x4F],
    &[0x9F, 0x17],
    &[0x5F, 0x20],
    &[0x5F, 0x24],
    &[0x5F, 0x28],
];
/// Those that have others inside.
const NESTS: [&[u8]; 4] = [&[0x61], &[0x70], &[0x77], &[0xBF, 0x0C]];

/// These, with values that were made up, one in another.
fn tags() -> impl Strategy<Value = Vec<u8>> {
    let tag = prop::sample::select(&TAGS);
    let one = (tag, prop::collection::vec(any::<u8>(), 0..40))
        .prop_map(|(tag, value)| [tag, &[value.len() as u8], &value].concat());
    one.prop_recursive(3, 12, 4, |inner| {
        (prop::sample::select(&NESTS), prop::collection::vec(inner, 0..4)).prop_map(|(tag, inner)| {
            let inner = inner.concat();
            [tag, &[0x81, inner.len().min(255) as u8], &inner].concat()
        })
    })
}

/// A list of one application, and then what the commands after it get, whatever they are.
fn listed(answers: &[Vec<u8>]) -> Anything {
    let list = vec![0x61, 9, 0x4F, 7, 0xA0, 0, 0, 0, 3, 0x10, 0x10, 0x90, 0];
    Anything([list].iter().chain(answers).cloned().collect(), 0)
}

const REFUSED: [u8; 2] = [0x6A, 0x83];

#[test]
fn a_list_that_there_is_no_room_for_is_missing() {
    for (files, is_whole) in [(64, true), (68, false)] {
        let options = [&[0x77, files + 2, 0x94, files][..], &vec![0; files.into()], &[0x90, 0]].concat();
        let answers = [vec![vec![0x90, 0], options], vec![REFUSED.to_vec(); 60]].concat();
        let mut card = chip(NUMBER, listed(&answers));
        let read = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
        assert_eq!((read.result, read.card.is_whole()), (Some(Ok(())), is_whole), "{files} bytes");
    }
}

#[test]
fn an_application_that_there_is_no_room_for_is_missing() {
    for (count, is_whole) in [(6, true), (7, false)] {
        let entries = (0..count).flat_map(|last| [0x61, 7, 0x4F, 5, 0xA0, 0, 0, 0, last]);
        let list = entries.chain([0x90, 0]).collect();
        let mut card = chip(NUMBER, Anything([vec![list], vec![REFUSED.to_vec(); 200]].concat(), 0));
        let read = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
        assert_eq!((read.result, read.card.is_whole()), (Some(Ok(())), is_whole), "{count} applications");
    }
}

/// Without a status it does not say no.
#[test]
fn an_answer_that_was_cut_is_a_loss() {
    for (last, is_whole) in [(&REFUSED[..], true), (&REFUSED[..1], false)] {
        let answers = [vec![vec![0x90, 0]; 2], vec![last.to_vec(); 60]].concat();
        let mut card = chip(NUMBER, listed(&answers));
        let read = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
        assert_eq!(read.card.is_whole(), is_whole);
    }
}

/// Knows its application only the first time that it is chosen.
struct Forgetful(Script, u8);

impl Application for Forgetful {
    fn chosen(&mut self) {
        self.0.chosen();
        self.1 += 1;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        if self.1 > 1 {
            answer.extend(&REFUSED);
            return Work::Done;
        }
        self.0.command(command, answer)
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

#[test]
fn an_application_that_does_not_open_again_is_a_loss() {
    for lost in 0..60 {
        let mut card = chip(NUMBER, Forgetful(Script::of(&case(NAMES[0])), 0));
        let mut at = 0;
        // As often as a block is asked for, so the card is chosen again.
        let harm = |_: &Frame| {
            at += 1;
            if (lost..lost + 4).contains(&at) { Harm::Lose } else { Harm::None }
        };
        let read = read(Reading::new(), &mut [&mut card], 5000, harm);
        // One that was refused before anybody saw it open says nothing.
        if read.card.is_whole() && read.card.number().is_some() {
            assert_same(NAMES[0], &read);
        }
    }
}

/// Both make up a new number each time that they get a field, so nothing but the number tells them apart.
#[test]
fn two_phones_never_become_one() {
    for moves in 0..60 {
        let number = |last| a::Identity { uid: a::Uid::Four([8, 0, 0, last]), ..NUMBER };
        let mut first = chip(number(1), Script::of(&case(NAMES[0])));
        let mut second = chip(number(2), Script::of(&case(NAMES[3])));
        let mut phones = Phones { all: [&mut first, &mut second], left: moves };
        let read = read(Reading::new(), &mut [&mut phones], 5000, |_| Harm::None);
        assert_eq!((read.result, read.card.is_whole()), (Some(Ok(())), true));
        let is_second = read.file.as_ref().is_some_and(|file| file.contains("UID: 08 00 00 02\n"));
        assert_same(NAMES[if is_second { 3 } else { 0 }], &read);
    }
}

fn assert_same(name: &str, reading: &Read) {
    let mut card = chip(NUMBER, Script::of(&case(name)));
    let whole = read(Reading::new(), &mut [&mut card], 5000, |_| Harm::None);
    assert!(reading.card.number() == whole.card.number(), "it has another number");
    assert!(reading.card.payments() == whole.card.payments(), "it has other payments");
}

/// The first one is taken away after that many frames, and the other one is there as soon as the field was off.
struct Phones<'a> {
    all: [&'a mut dyn Card; 2],
    left: usize,
}

impl Card for Phones<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        if self.left == 0 {
            return self.all[1].heard(frame);
        }
        self.left -= 1;
        self.all[0].heard(frame)
    }

    fn field_lost(&mut self) {
        self.all.iter_mut().for_each(|phone| phone.field_lost());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn bad_air_makes_nothing_up(name in prop::sample::select(&NAMES), harms in harms()) {
        let mut card = chip(NUMBER, Script::of(&case(name)));
        check(name, &read(Reading::new(), &mut [&mut card], 20_000, one_by_one(harms)))?;
    }

    #[test]
    fn a_card_can_leave_at_any_moment(name in prop::sample::select(&NAMES), stay in 0..100_usize, harms in harms()) {
        let mut card = chip(NUMBER, Script::of(&case(name)));
        check(name, &read(Reading::new(), &mut [&mut card], stay, one_by_one(harms)))?;
    }

    /// The parts of two cards never become one.
    #[test]
    fn two_cards_stay_two(last: u8, harms in harms()) {
        let other = a::Identity { uid: a::Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, last]), ..NUMBER };
        prop_assume!(other != NUMBER);
        let mut first = chip(NUMBER, Script::of(&case(NAMES[0])));
        let mut second = chip(other, Script::of(&case(NAMES[3])));
        let read = read(Reading::new(), &mut [&mut first, &mut second], 20_000, one_by_one(harms));
        let theirs = format!("\nUID: 04 11 22 33 44 55 {last:02X}\n");
        let is_second = read.file.as_ref().is_some_and(|file| file.contains(&theirs));
        check(NAMES[if is_second { 3 } else { 0 }], &read)?;
    }

    #[test]
    fn whatever_a_card_says_ends(
        answers in prop::collection::vec((prop::collection::vec(tags(), 0..4), prop::bool::weighted(0.8)), 1..40),
    ) {
        // The list has one, so that it goes on.
        let list = vec![0x61, 9, 0x4F, 7, 0xA0, 0, 0, 0, 3, 0x10, 0x10, 0x90, 0];
        let answers = answers.into_iter().map(|(tags, is_good)| {
            let status = if is_good { [0x90, 0x00] } else { [0x6A, 0x83] };
            [tags.concat(), status.to_vec()].concat()
        });
        let mut card = chip(NUMBER, Anything([list].into_iter().chain(answers).collect(), 0));
        let read = read(Reading::new(), &mut [&mut card], 100_000, |_| Harm::None);
        prop_assert!(read.result.is_some());
        let file = read.file.expect("it was found");
        prop_assert_eq!(save_again(&file), Ok(file));
    }
}
