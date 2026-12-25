// SPDX-License-Identifier: GPL-3.0-only

//! MIFARE Ultralight, NTAG and Type 4 Tags. The reasons are in the README of the oracle, under "NFC".

mod cards;
mod readers;
mod type_4;

use oxiflipper_golden::quote;
use oxiflipper_nfc::file::{Stored, load, save};
use oxiflipper_nfc::{Card as _, Frame, Protocol, Reply, a};
use oxiflipper_ultralight::{Card, Emulated, Loading, Model};
use serde_json::Value;

use crate::chance::Chance;
use crate::nfc_base::{frame, talk, unhex, written};
use crate::oracle::Oracle;
use crate::tally::Tally;

pub fn compare(oracle: &mut Oracle, chance: &mut Chance, scale: usize) -> Vec<Tally> {
    let mut tallies = vec![cards::any_frames(oracle, chance, 20 * scale)];
    tallies.extend(readers::reading(oracle, chance, scale / 2));
    tallies.extend(readers::writing(oracle, chance, scale / 2));
    tallies.extend(type_4::compare(oracle, chance, scale));
    tallies
}

/// The oracle takes 1 as the first number that comes out of chance.
const RANDOM: u64 = 0x0102_0304_0506_0708;

/// The file of a card, as a word for the oracle.
fn file(card: &impl Stored) -> String {
    quote(text(card).as_bytes())
}

fn text(card: &impl Stored) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    let mut piece = [0; 256];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

/// The file that Momentum saved.
fn saved(answer: &Value) -> String {
    answer["saved"].as_str().expect("the card is saved").to_owned()
}

/// Lets a reader of Momentum's talk with a card of ours. The oracle has no way to ask us in the middle, so it is told what our
/// card would say to what it said the last time, until that is what it was told. `replay` takes such a talk to a new card.
fn agree<R>(oracle: &mut Oracle, question: &str, replay: impl Fn(&[&str]) -> (Vec<String>, R)) -> (Value, R) {
    let mut answers = Vec::new();
    for _ in 0..1000 {
        let value = match oracle.ask(&format!("{question} {}", answers.join(" "))) {
            Ok(value) => value,
            Err(crash) => panic!("{} at {question}", crash.0),
        };
        let talk = talk(&value);
        let (said, result) = replay(&talk);
        if talk.iter().filter_map(|line| line.strip_prefix("card ")).eq(&said) {
            return (value, result);
        }
        answers = said;
    }
    panic!("the two never agree: {question}")
}

fn loaded(text: &str) -> Card {
    let mut card = Card::new();
    load(text.as_bytes(), Protocol::Ultralight, &mut Loading::new(&mut card)).expect("Momentum's file is right");
    card
}

/// A frame as the oracle writes it: `0A/4` has 4 bits.
fn heard(word: &str) -> Frame {
    match word.split_once('/') {
        Some((byte, bits)) => {
            let mut frame = Frame::new();
            frame.push_bits(unhex(byte)[0], bits.parse().expect("a number of bits"));
            frame
        }
        None => frame(&unhex(word)),
    }
}

/// Our card, as the oracle talks about one.
struct OurCard<'a>(a::Chip<Emulated<'a>>);

impl<'a> OurCard<'a> {
    fn new(card: &'a mut Card) -> Self {
        Self(a::Chip::new(card.identity, Emulated::new(card, RANDOM)))
    }

    fn hears(&mut self, question: &str) -> Option<String> {
        match self.0.heard(&heard(question)) {
            Reply::Send { frame, .. } => Some(written(frame)),
            _ => None,
        }
    }

    fn card(&self) -> &Card {
        self.0.tag().card()
    }

    /// What is not a frame: the field, and being chosen.
    fn feels(&mut self, line: &str) {
        match line {
            "wake" => self.0.chosen(),
            "off" => self.0.field_lost(),
            _ => {}
        }
    }
}

/// A tag of this model with something on every page. What guards it is chance too, but what is odd stays rare, so that most
/// conversations get somewhere.
fn a_card(chance: &mut Chance, model: Model) -> Card {
    let mut card = Card::new();
    let random = std::array::from_fn(|_| chance.byte());
    card.renew(model, chance.one_in(2), random);
    for at in model.user_pages().into_iter().flatten() {
        if !chance.one_in(4) {
            card.set(at, page(chance));
        }
    }
    if model.has_signature() {
        card.signature = std::array::from_fn(|_| chance.byte());
    }
    if chance.one_in(4) {
        card.set(3, [0xE1, 0x10, chance.byte(), chance.byte() & 0x0F]);
    }
    if chance.one_in(4) {
        let [a, b, ..] = card.page(2).expect("a new card is whole");
        card.set(2, [a, b, chance.byte() & chance.byte(), chance.byte() & chance.byte()]);
    }
    if let Some(first) = model.settings() {
        let pages = model.user_pages()[0].end;
        let guarded = if chance.one_in(2) { 0xFF } else { chance.below(usize::from(pages) + 12) as u8 };
        let mirror = if chance.one_in(2) { chance.byte() & 0xF4 } else { 0 };
        let mirror_page = if mirror == 0 { 0 } else { chance.below(usize::from(pages) + 4) as u8 };
        card.set(first, [mirror, 0, mirror_page, guarded]);
        let access =
            chance.pick(&[0, 0x80]) | chance.pick(&[0, 0, 0x40, 0x10, 0x10, 0x18, 0x20]) | chance.pick(&[0, 1, 3]);
        card.set(first + 1, [access, 5, 0, 0]);
        card.set(first + 2, page(chance));
        card.set(first + 3, [chance.byte(), chance.byte(), 0, 0]);
        if chance.one_in(4) && !model.has_sectors() && first != 16 {
            card.set(
                first - 1,
                [chance.byte() & chance.byte(), chance.byte() & chance.byte(), chance.byte() & 0x3F, 0],
            );
        }
    }
    if model == Model::UltralightC {
        (44..48).for_each(|at| card.set(at, page(chance)));
        card.set(42, [if chance.one_in(2) { 0x30 } else { chance.below(0x31) as u8 }, 0, 0, 0]);
        card.set(43, [chance.byte() & 1, 0, 0, 0]);
    }
    for counter in &mut card.counters {
        *counter = Some(if chance.one_in(4) { 0xFF_FFFF - chance.below(3) as u32 } else { chance.below(5000) as u32 });
    }
    for flag in &mut card.tearing {
        *flag = Some(if chance.one_in(4) { chance.byte() } else { 0xBD });
    }
    card
}

fn page(chance: &mut Chance) -> [u8; 4] {
    std::array::from_fn(|_| chance.byte())
}
