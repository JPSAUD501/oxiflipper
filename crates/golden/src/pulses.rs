// SPDX-License-Identifier: GPL-3.0-only

//! Pulses are written in one of two ways, whichever is shorter. Both are lists of signed durations:
//!
//! - as they are: `9000 -4500 560 -560`, which suits what a receiver heard,
//! - the different ones first, and then which one comes when: `9000 -4500 560 -560 -1690 / 0123242323`, which suits what
//!   an encoder made. `(01)16 ` is `01` sixteen times.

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
    let packed = join(&different) + SEPARATOR + &shorten(&order);
    if packed.len() < plain.len() { packed } else { plain }
}

pub fn unpack_pulses(text: &str) -> Vec<i32> {
    let Some((different, order)) = text.split_once(SEPARATOR) else { return numbers(text) };
    let different = numbers(different);
    let pulse = |digit: u8| DIGITS.iter().position(|other| *other == digit).and_then(|i| different.get(i));
    expand(order)
        .bytes()
        .map(|digit| *pulse(digit).unwrap_or_else(|| panic!("there is no such pulse: {text}")))
        .collect()
}

/// Writes what repeats only once. A space ends the count.
fn shorten(mut order: &str) -> String {
    const LONGEST: usize = 4;
    let mut short = String::new();
    while !order.is_empty() {
        let best = (1..=LONGEST.min(order.len()))
            .map(|size| {
                let unit = &order[..size];
                let count = order.as_bytes().chunks(size).take_while(|chunk| *chunk == unit.as_bytes()).count();
                (format!("({unit}){count} "), size * count)
            })
            .max_by_key(|(written, digits)| digits.saturating_sub(written.len()))
            .filter(|(written, digits)| written.len() < *digits);
        let digits = match best {
            Some((written, digits)) => {
                short += &written;
                digits
            }
            None => {
                short += &order[..1];
                1
            }
        };
        order = &order[digits..];
    }
    short.trim_end().to_owned()
}

fn expand(order: &str) -> String {
    let mut parts = order.split('(');
    let mut digits = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (unit, rest) = part.split_once(')').unwrap_or_else(|| panic!("a repeat has no end: {order}"));
        let (count, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let count = count.parse().unwrap_or_else(|_| panic!("{count} is not a count: {order}"));
        digits += &unit.repeat(count);
        digits += rest;
    }
    digits
}

fn join(pulses: &[i32]) -> String {
    pulses.iter().map(i32::to_string).collect::<Vec<_>>().join(" ")
}

fn numbers(text: &str) -> Vec<i32> {
    text.split_whitespace().map(|word| word.parse().unwrap_or_else(|_| panic!("{word} is not a pulse"))).collect()
}
