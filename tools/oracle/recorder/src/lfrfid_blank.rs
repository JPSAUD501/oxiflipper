// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's field tells a blank card, and what a model of that card then holds.

use oxiflipper_golden::Case;
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, words};

const PASSWORD_IS_NEEDED: u32 = 1 << 4;
const LOGIN_IS_NEEDED: u32 = 1 << 20;
const EM4100: &str = "EM4100 5800856402";

#[derive(Deserialize)]
struct Written {
    t5577: Option<Vec<u32>>,
    em4305: Option<Vec<u32>>,
}

#[derive(Deserialize)]
struct Burned {
    card: Vec<u32>,
    field: Vec<i32>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    every_protocol_arrives(oracle);
    let cases = blanks(oracle);
    book.write("lfrfid/blanks", cases);
}

/// `lfrfid/cards` has the blocks of every protocol. Here they go through the field, and have to come out the same.
fn every_protocol_arrives(oracle: &mut Oracle) {
    for card in oxiflipper_golden::open("lfrfid/cards").cases() {
        let (protocol, data) = card.name().split_once(' ').expect("a card has a protocol and data");
        let card = format!("\"{}\" {data}", protocol.replace('_', " "));
        let Ok(written) = oracle.ask::<Written>(&format!("lfrfid write {card}")) else { continue };
        for (chip, expected) in [("t5577", written.t5577), ("em4305", written.em4305)] {
            let Some(expected) = expected else { continue };
            let Ok(burned) = oracle.ask::<Burned>(&format!("lfrfid burn {chip} write {card}")) else { continue };
            if !burned.card.starts_with(&expected) {
                oracle.note(format!("{card} is not on the {chip} as Momentum meant it"));
            }
        }
    }
}

fn hex(words: &[u32]) -> String {
    words.iter().map(|word| format!("{word:08X}")).collect::<Vec<_>>().join(" ")
}

/// Its name, the chip, what the app does, and the words of the card that are not zero before that.
type Burn = (&'static str, &'static str, String, &'static [(usize, u32)]);

fn blanks(oracle: &mut Oracle) -> Vec<Case> {
    const LOCKED: &[(usize, u32)] = &[(0, PASSWORD_IS_NEEDED), (7, 0x1122_3344)];
    let cases: [Burn; 11] = [
        ("a new T5577", "t5577", format!("write {EM4100}"), &[]),
        ("a T5577 that asks for a password", "t5577", format!("write {EM4100}"), LOCKED),
        ("the right password", "t5577", format!("write-with-password 11223344 {EM4100}"), LOCKED),
        ("a wrong password", "t5577", format!("write-with-password 11223345 {EM4100}"), LOCKED),
        ("a password that a T5577 does not ask for", "t5577", format!("write-with-password 11223344 {EM4100}"), &[]),
        ("a new T5577 gets a password", "t5577", format!("set-password 11223344 {EM4100}"), &[]),
        // The password of the card is what was in block 7, as soon as block 0 says that it needs one.
        (
            "a T5577 with something in block 7 gets a password",
            "t5577",
            format!("set-password 11223344 {EM4100}"),
            &[(7, 5)],
        ),
        ("the password is taken away", "t5577", "clear 11223344".to_owned(), LOCKED),
        ("a wrong password does not take it away", "t5577", "clear 11223345".to_owned(), LOCKED),
        ("a new EM4305", "em4305", format!("write {EM4100}"), &[]),
        ("an EM4305 that asks for a login", "em4305", format!("write {EM4100}"), &[(4, LOGIN_IS_NEEDED)]),
    ];
    let mut recorded = Vec::new();
    for (name, chip, how, before) in cases {
        let mut question = format!("lfrfid burn {chip} {how}");
        let mut card = vec![0; if chip == "t5577" { 8 } else { 16 }];
        for (word, value) in before {
            card[*word] = *value;
            question += &format!(" {word} {value}");
        }
        let Ok(burned) = oracle.ask::<Burned>(&question) else { continue };
        let mut case = Case::new(name);
        case.add("card", chip);
        case.add("app", &how);
        case.add("before", hex(&card));
        case.add("after", hex(&burned.card));
        // One word of each kind of frame says how all of them go. The rest is the same with other bits.
        let shown = match name {
            "a new T5577" | "the right password" => Some(2),
            "a new EM4305" => Some(1),
            _ => None,
        };
        if let Some(frames) = shown {
            case.add("field_cycles", words(first_frames(&burned.field, frames)));
        }
        recorded.push(case);
    }
    recorded
}

/// A T5577 gets a frame and a reset after it, and each of them starts with the only gap of its length.
fn first_frames(field: &[i32], frames: usize) -> &[i32] {
    let longest = field.iter().map(|cycles| -cycles).max().expect("the field was turned off");
    let mut starts = field.iter().enumerate().filter(|(_, cycles)| -**cycles == longest).map(|(place, _)| place);
    let end = starts.nth(frames).unwrap_or(field.len());
    &field[..end]
}
