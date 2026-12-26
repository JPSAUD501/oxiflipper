// SPDX-License-Identifier: GPL-3.0-only

//! What every family of NFC cards stands on. The reasons are in the README of the oracle, under "NFC".

mod card;
pub mod files;
mod readers;

pub use files::text;
pub use readers::heard_frame;

use oxiflipper_golden::quote;
use oxiflipper_nfc::blocks::{Application, Ats, Message, Work};
use oxiflipper_nfc::{Checksum, Frame, a};
use serde_json::Value;

use crate::chance::Chance;
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

pub fn compare(oracle: &mut Oracle, chance: &mut Chance, scale: usize) -> Vec<Tally> {
    vec![
        files::files(oracle, chance, 20 * scale),
        files::introductions(oracle, chance, 10 * scale),
        checksums(oracle, chance, 5 * scale),
        card::any_frames(oracle, chance, 20 * scale),
        readers::both(oracle, chance, 20 * scale),
        readers::theirs_with_our_card(oracle, chance, 2 * scale),
        readers::ours_with_their_card(oracle, chance, 2 * scale, readers::Air::Good),
        readers::ours_with_their_card(oracle, chance, 2 * scale, readers::Air::Bad),
    ]
}

fn checksums(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Checksums");
    for _ in 0..count {
        let (name, kind) =
            chance.pick(&[("iso14443a", Checksum::A), ("iso14443b", Checksum::B), ("felica", Checksum::F)]);
        let length = 1 + chance.below(250);
        let bytes = chance.bytes(length);
        let theirs = oracle.ask(&format!("nfc crc {name} {}", hex(&bytes))).unwrap_or_else(never);
        if theirs["crc"].as_str() == Some(&hex(&kind.of(&bytes))) {
            tally.same("the same");
        } else {
            tally.differ(name, None, || hex(&bytes));
        }
    }
    tally
}

fn never(Crash(place): Crash) -> Value {
    panic!("Momentum stopped at {place}, where it never does")
}

/// `bit_buffer_copy_right` does not take nothing, and a short block has not all that is read of it.
fn is_an_empty_block(Crash(place): &Crash) -> bool {
    place.starts_with("lib/toolbox/bit_buffer.c:")
}

const EMPTY_BLOCK: &str = "an empty block stops Momentum";

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2).map(|two| std::str::from_utf8(two).expect("it is hex"));
    digits.map(|two| u8::from_str_radix(two, 16).expect("it is hex")).collect()
}

pub fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

pub fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

/// As the oracle writes it.
pub fn written(frame: &Frame) -> String {
    if frame.is_whole() { hex(frame.bytes()) } else { format!("{}/{}", hex(frame.bytes()), frame.bits()) }
}

fn checked(bytes: &[u8]) -> Vec<u8> {
    [bytes, &Checksum::A.of(bytes)].concat()
}

pub fn talk(answer: &Value) -> Vec<&str> {
    let lines = answer["talk"].as_array().expect("there is a talk");
    lines.iter().map(|line| line.as_str().expect("a line is a text")).collect()
}

/// A number that a card can have: 88 has a meaning of its own at the start of each part.
fn a_number(chance: &mut Chance, length: usize) -> Vec<u8> {
    let mut number = chance.bytes(length);
    for at in (0..length).step_by(3) {
        number[at] &= 0x7F;
    }
    number
}

/// How a card says it talks, with its length in front. The frames that it takes are of 16 to 256 bytes.
fn an_ats(chance: &mut Chance) -> Vec<u8> {
    let t0 = chance.byte() & 0x70 | chance.below(9) as u8;
    let mut ats = vec![0, t0];
    if t0 & 0x10 != 0 {
        ats.push(0x80);
    }
    if t0 & 0x20 != 0 {
        ats.push((chance.below(15) << 4 | chance.below(4)) as u8);
    }
    if t0 & 0x40 != 0 {
        ats.push(chance.below(4) as u8);
    }
    let history = chance.below(5);
    ats.extend(chance.bytes(history));
    ats[0] = ats.len() as u8;
    ats
}

/// The same card for both.
struct Card {
    identity: a::Identity,
    ats: Vec<u8>,
}

impl Card {
    fn new(number: &[u8], ats: Vec<u8>) -> Self {
        let uid = a::Uid::new(number).expect("a number has 4, 7 or 10 bytes");
        Self { identity: a::Identity { uid, atqa: [3, 0x44], sak: 0x20 }, ats }
    }

    fn ats(&self) -> Ats {
        Ats::new(&self.ats).expect("it is a good one")
    }

    fn file(&self) -> String {
        let mut file = format!(
            "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ISO14443-4A\nUID: {}\nATQA: 03 44\nSAK: 20\nT0: {:02X}\n",
            spaced(self.identity.uid.bytes()),
            self.ats[1]
        );
        let names = ["TA(1)", "TB(1)", "TC(1)"].iter().enumerate();
        let names = names.filter(|(at, _)| self.ats[1] >> (4 + at) & 1 != 0);
        let mut rest = self.ats[2..].iter();
        for ((_, name), byte) in names.zip(&mut rest) {
            file += &format!("{name}: {byte:02X}\n");
        }
        if !rest.as_slice().is_empty() {
            file += &format!("T1...Tk: {}\n", spaced(rest.as_slice()));
        }
        quote(file.as_bytes())
    }
}

/// The app of the oracle's card.
struct Repeating;

impl Application for Repeating {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        answer.extend(&repeated(command));
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

fn repeated(command: &[u8]) -> Vec<u8> {
    [command, &[0x90, 0]].concat()
}

fn some_commands(chance: &mut Chance, most: usize, longest: usize) -> Vec<Vec<u8>> {
    let count = 1 + chance.below(most);
    (0..count)
        .map(|_| {
            let length = 1 + chance.below(longest);
            chance.bytes(length)
        })
        .collect()
}
