// SPDX-License-Identifier: GPL-3.0-only

//! 125 kHz cards, against the recorded answers of Momentum and the sources of Proxmark3.

mod cards;
mod decode;
mod files;
mod proxmark;
mod writes;

use oxiflipper_rfid::{Card, Protocol};

/// The card of a name such as `Radio_Key 02652DAB16E0`. What comes after the data is about the case.
fn card(name: &str) -> Card {
    let mut words = name.split(' ');
    let mut word = || words.next().expect("it has a protocol and data");
    let protocol = Protocol::named(&word().replace('_', " ")).expect("it is one of ours");
    let digits: Vec<char> = word().chars().collect();
    let data = digits.chunks(2).map(|pair| u8::from_str_radix(&String::from_iter(pair), 16).expect("it is hex"));
    Card::new(protocol, &data.collect::<Vec<u8>>()).expect("it is as long as the protocol wants")
}

/// How the recorded files write a card.
fn name(card: &Card) -> String {
    format!("{} {}", card.protocol().name().replace(' ', "_"), hex(card.data()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
