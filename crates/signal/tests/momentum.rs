// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's own helpers say to the same bits and pulses.

use oxiflipper_golden::open;
use oxiflipper_signal::{Debounce, Digest, Joined, Level, Manchester, Pulse, bits};

fn number(word: &str) -> u32 {
    word.parse().expect("it is a number")
}

fn bytes(hex: &str) -> Vec<u8> {
    let digits = (0..hex.len()).step_by(2).map(|at| &hex[at..at + 2]);
    digits.map(|digits| u8::from_str_radix(digits, 16).expect("it is hex")).collect()
}

fn pulses(words: &[&str]) -> Vec<Pulse> {
    let pulse = |word: &&str| match word.strip_prefix('-') {
        Some(length) => Pulse::low(number(length)),
        None if *word == "0" => Pulse::low(0),
        None => Pulse::high(number(word)),
    };
    words.iter().map(pulse).collect()
}

#[test]
fn digests_are_those_of_momentum() {
    for case in open("library/digests").cases() {
        let words: Vec<&str> = case.name().split(' ').collect();
        let [kind, generator, key, message] = words[..] else { panic!("{} is not a question", case.name()) };
        let digest = Digest {
            width: if kind == "16" { 16 } else { 8 },
            generator: number(generator) as u16,
            key: number(key) as u16,
            is_reflected: kind == "8-reflected",
        };
        assert_eq!(u32::from(digest.of(&bytes(message))), number(case.get("sum")), "{}", case.name());
    }
}

#[test]
fn pulses_are_those_of_momentum() {
    for case in open("library/pulses").cases() {
        let words: Vec<&str> = case.name().split(' ').collect();
        let theirs = pulses(&case.get("pulses").split(' ').collect::<Vec<_>>());
        let ours: Vec<Pulse> = match words[..] {
            // A 1 starts low there.
            ["manchester", half, ones] => {
                Manchester::pulses(ones.chars().map(|bit| Level::from(bit == '0')), number(half)).collect()
            }
            ["spread", side, count, length, all] => {
                let count = number(count) as usize;
                let from = if side == "right" { count.next_multiple_of(8) - count } else { 0 };
                bits::pulses(&bytes(all), from, count, number(length)).collect()
            }
            ["filter", shortest, ref heard @ ..] => {
                let mut debounce = Debounce::new(number(shortest));
                // The worker takes it that there was silence before, and never gives the last pulse.
                let heard = [Pulse::low(0)].into_iter().chain(pulses(heard));
                heard.filter_map(|pulse| debounce.feed(pulse)).collect()
            }
            ["join", ref heard @ ..] => {
                let mut all: Vec<Pulse> = Joined::new(pulses(heard)).collect();
                // It leaves out what is low at the start, and keeps up to two pairs until more comes.
                if all[0].level() == Level::Low {
                    all.remove(0);
                }
                assert!(all.len() <= theirs.len() + 5, "{}: {all:?}", case.name());
                all.truncate(theirs.len());
                all
            }
            _ => panic!("{} is not a question", case.name()),
        };
        assert_eq!(ours, theirs, "{}", case.name());
    }
}
