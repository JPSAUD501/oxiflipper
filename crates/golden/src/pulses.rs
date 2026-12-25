// SPDX-License-Identifier: GPL-3.0-only

//! Pulses are written in one of two ways, whichever is shorter. Both are lists of signed microseconds:
//!
//! - as they are: `9000 -4500 560 -560`, which suits what a receiver heard,
//! - the different ones first, and then which one comes when: `9000 -4500 560 -560 -1690 / 0123242323`, which suits what
//!   an encoder made.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const SEPARATOR: &str = " / ";

pub fn pack_pulses(pulses: &[i32]) -> String {
    let plain = join(pulses);
    let mut different: Vec<i32> = Vec::new();
    let mut order = String::new();
    for pulse in pulses {
        let i = different.iter().position(|other| other == pulse).unwrap_or_else(|| {
            different.push(*pulse);
            different.len() - 1
        });
        let Some(digit) = DIGITS.get(i) else { return plain };
        order.push(char::from(*digit));
    }
    let packed = join(&different) + SEPARATOR + &order;
    if packed.len() < plain.len() { packed } else { plain }
}

pub fn unpack_pulses(text: &str) -> Vec<i32> {
    let Some((different, order)) = text.split_once(SEPARATOR) else { return numbers(text) };
    let different = numbers(different);
    let pulse = |digit: u8| DIGITS.iter().position(|other| *other == digit).and_then(|i| different.get(i));
    order.bytes().map(|digit| *pulse(digit).unwrap_or_else(|| panic!("there is no such pulse: {text}"))).collect()
}

fn join(pulses: &[i32]) -> String {
    pulses.iter().map(i32::to_string).collect::<Vec<_>>().join(" ")
}

fn numbers(text: &str) -> Vec<i32> {
    text.split_whitespace().map(|word| word.parse().unwrap_or_else(|_| panic!("{word} is not a pulse"))).collect()
}
