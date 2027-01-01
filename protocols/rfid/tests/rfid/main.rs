// SPDX-License-Identifier: GPL-3.0-only

//! 125 kHz cards, against the recorded answers of Momentum and the sources of Proxmark3.

mod cards;
mod decode;
mod dump;
mod files;
mod proxmark;
mod waves;
mod writes;

use oxiflipper_rfid::{CYCLE, Card, Demodulation, Protocol};
use oxiflipper_signal::Pulse;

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

/// What a reader sees: the level, or for the cards that turn the phase of a wave of two cycles, that phase.
fn seen(card: &Card) -> impl Iterator<Item = Pulse> {
    let is_phase = card.protocol().demodulation() == Demodulation::Psk;
    let sent = card.encoder().flat_map(|pulse| (0..pulse.length() / CYCLE).map(move |_| pulse.level()));
    let mut levels = sent.step_by(if is_phase { 2 } else { 1 }).peekable();
    let step = if is_phase { 2 * CYCLE } else { CYCLE };
    std::iter::from_fn(move || {
        let level = levels.next()?;
        let mut length = step;
        while levels.next_if_eq(&level).is_some() {
            length += step;
        }
        Some(Pulse::new(level, length))
    })
}
