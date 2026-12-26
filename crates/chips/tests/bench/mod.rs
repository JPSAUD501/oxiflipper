// SPDX-License-Identifier: GPL-3.0-only

//! A chip on the bench: registers that a driver writes and reads.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::str::FromStr;

use oxiflipper_chips::{Chip, Failed, Step};
use oxiflipper_golden::Case;

/// What a chip does with the bytes that it gets, and with the count of the bytes that are wanted from it.
pub trait Bench {
    fn write(&mut self, bytes: &[u8]);

    fn read(&mut self, count: usize) -> Vec<u8>;

    fn is_there(&self, _address: Option<u8>) -> bool {
        true
    }
}

/// Carries out one step.
pub fn turn<C: Chip>(chip: &mut C, bench: &mut impl Bench) -> Option<C::Fact> {
    if !bench.is_there(chip.address()) && !matches!(chip.step(), Step::Wait(_)) {
        return chip.answer(Err(Failed));
    }
    let answer = match chip.step() {
        Step::Write(bytes) => {
            bench.write(&bytes);
            Vec::new()
        }
        Step::Read(count) => bench.read(count),
        Step::Ask(bytes, count) => {
            bench.write(&bytes);
            bench.read(count)
        }
        Step::Wait(_) => Vec::new(),
    };
    chip.answer(Ok(&answer))
}

/// Goes on until the driver has something to say.
pub fn fact<C: Chip>(chip: &mut C, bench: &mut impl Bench) -> C::Fact {
    (0..2000).find_map(|_| turn(chip, bench)).expect("the driver says something sooner or later")
}

/// Registers of one byte each, where a read or a write goes on to the next one.
pub struct Registers {
    pub bytes: [u8; 256],
    pub place: u8,
}

impl Registers {
    pub const fn new() -> Self {
        Self { bytes: [0; 256], place: 0 }
    }

    pub fn put(&mut self, at: u8, bytes: &[u8]) {
        for (at, byte) in (usize::from(at)..).zip(bytes) {
            self.bytes[at] = *byte;
        }
    }
}

impl Bench for Registers {
    fn write(&mut self, bytes: &[u8]) {
        let [place, values @ ..] = bytes else { return };
        self.place = *place;
        self.put(*place, values);
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        self.bytes[usize::from(self.place)..][..count].to_vec()
    }
}

/// The numbers of a field.
pub fn numbers<T: FromStr>(text: &str) -> Vec<T> {
    text.split_whitespace()
        .map(|word| word.parse().ok().unwrap_or_else(|| panic!("{word} is no such number")))
        .collect()
}

pub fn number<T: FromStr>(case: &Case, key: &str) -> T {
    case.get(key).parse().ok().unwrap_or_else(|| panic!("{}: {key} is no such number", case.name()))
}

/// Both were counted with 32 bits, in another order.
#[track_caller]
pub fn near(ours: f32, theirs: f32, what: &str) {
    assert!((ours - theirs).abs() <= theirs.abs() * 2e-6 + 1e-9, "{what}: {ours} and not {theirs}");
}

/// The cases of which the name starts with this word, and the rest of the name.
pub fn named<'a>(cases: &'a [Case], word: &str) -> Vec<(&'a str, &'a Case)> {
    let found = cases.iter().filter_map(|case| Some((case.name().strip_prefix(word)?.trim(), case)));
    let found = found.collect::<Vec<_>>();
    assert!(!found.is_empty(), "nothing is called {word}");
    found
}
