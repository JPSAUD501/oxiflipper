// SPDX-License-Identifier: GPL-3.0-only

//! What is heard in a signal, against what Momentum hears in the same one.

use oxiflipper_golden::Case;
use oxiflipper_rfid::{CYCLE, Decoder, Demodulation, Reader};
use oxiflipper_signal::{Decoder as _, Level, Pulse};
use proptest::prelude::*;

use crate::{card, name, seen};

/// A low pulse is below zero.
fn pulse(signed: i32) -> Pulse {
    Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())
}

fn demodulation(case: &Case) -> Demodulation {
    match case.get("demodulation") {
        "ASK" => Demodulation::Ask,
        "PSK" => Demodulation::Psk,
        other => panic!("nobody listens as {other}"),
    }
}

/// The pulses of all the rounds, one after the other.
fn signal(case: &Case) -> Vec<i32> {
    let mut signal: Vec<i32> = Vec::new();
    let rounds = case.get("rounds").parse().expect("it is a number");
    for length in case.pulses("pulses").repeat(rounds) {
        match signal.last_mut() {
            Some(last) if last.signum() == length.signum() => *last += length,
            _ => signal.push(length),
        }
    }
    signal
}

fn hear(demodulation: Demodulation, signal: &[i32]) -> Vec<String> {
    let mut decoder = Decoder::new(demodulation);
    // A pulse is over when the next one has come.
    let end = signal.last().map(|last| -1000 * last.signum());
    signal.iter().copied().chain(end).filter_map(|length| decoder.feed(pulse(length))).map(|card| name(&card)).collect()
}

/// We hear a card in every round, and upstream mostly in every second one: it forgets what it had of the next.
#[test]
fn upstreams_signals_are_heard_as_the_same_cards() {
    let mut wrong = Vec::new();
    for case in oxiflipper_golden::open("lfrfid/decode").cases() {
        let sent = card(case.name()).as_heard().map(|card| name(&card)).expect("upstream hears it");
        let ours = hear(demodulation(case), &signal(case));
        // A card takes its clock from the field, so a phase is never percents too long. Upstream mostly hears nothing then,
        // or cards that nobody sent.
        let is_possible = demodulation(case) == Demodulation::Ask || !case.name().ends_with("percent");
        let theirs = case.all("heard").filter(|heard| *heard == sent).count();
        if ours.iter().any(|heard| *heard != sent) || is_possible && ours.len() < theirs {
            wrong.push(format!("{}: {ours:?}, and upstream {theirs} times", case.name()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each of these has something in it that hides the card, or looks like another one that comes first.
#[test]
fn a_card_is_believed_as_itself() {
    let cards = [
        // Eight bits that are the same may be heard as nine. Upstream takes this one for 4944544BA3C2D007.
        ("Idteck 4944544BA3C2D00E", 0),
        // Whoever expects the wave in the wrong place loses the short bits, and what is left is Keri 81FFFFFF.
        ("Indala26 7BDBD5B0", 12),
        // The checksum ends in as many ones as the start has, which makes a row of 16. Upstream never hears it.
        ("PAC/Stanley FB158F00", 0),
        // It ends as a Noralsy starts, and the zeros behind it add up. Upstream takes it for that.
        ("InstaFob 00107060777614C9", 0),
    ];
    for (name, longer) in cards {
        let sent = card(name);
        for skip in 0..64 {
            let mut reader = Reader::new(sent.protocol().demodulation());
            let heard = seen(&sent).skip(skip).take(3000).find_map(|pulse| {
                let high = pulse.level() == Level::High;
                let length = if high { pulse.length() + longer } else { pulse.length() - longer };
                reader.feed(Pulse::new(pulse.level(), length))
            });
            assert_eq!(heard, Some(sent), "{name} from pulse {skip} on");
        }
    }
}

/// Both of these send what a HID card may send too. Whoever starts to listen in the middle of a round has heard enough for
/// the other one first.
#[test]
fn it_does_not_matter_where_a_signal_starts() {
    for name in ["H10301 5E8005", "FDX-A 61EA75D31F"] {
        let sent = card(name);
        // One round and a little more, one wave after the other.
        for skip in (0..2 * 96 * 7).step_by(5) {
            let mut decoder = Decoder::new(Demodulation::Ask);
            let mut heard = sent.encoder().skip(skip).take(5 * 2 * 96 * 7).filter_map(|pulse| decoder.feed(pulse));
            assert!(heard.all(|heard| heard == sent), "{name} from pulse {skip} on");
        }
    }
}

#[test]
fn a_card_is_believed_when_it_came_often_enough() {
    let card = card("EM4100 5800856402");
    let mut reader = Reader::new(Demodulation::Ask);
    // The same card has to come four times, after at most two rounds to find where it starts. One is 64 bits of 64 cycles.
    let round = 64 * 64 * CYCLE;
    let mut time = 0;
    let heard = card.encoder().find_map(|pulse| {
        time += pulse.length();
        reader.feed(pulse)
    });
    assert_eq!(heard, Some(card));
    assert!((4 * round..6 * round).contains(&time), "{} rounds", time / round);
}

proptest! {
    /// Whatever comes from the field, it is no reason to stop.
    #[test]
    fn noise_does_no_harm(
        is_ask: bool,
        signal in prop::collection::vec(prop_oneof![1..700i32, Just(64), Just(256), Just(1_000_000)], 0..3000),
    ) {
        let mut reader = Reader::new(if is_ask { Demodulation::Ask } else { Demodulation::Psk });
        for (at, length) in signal.into_iter().enumerate() {
            reader.feed(pulse(if at % 2 == 0 { length } else { -length }));
        }
    }
}
