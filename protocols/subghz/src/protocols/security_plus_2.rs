// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse, bits};

use super::rolling::{Halves, Lengths, LongBits, Sent, other_button};
use super::{Kind, Listener};
use crate::{Code, Extra, Fact, Key, Press, Protocol, Refused, Remote, Secret, Step};

/// Chamberlain's Security+ 2.0.
///
/// A code comes in two halves. The counter, with its bits turned around, is a number of eighteen digits from 0 to 2, and
/// each half has nine of them. The first four of a half also say in which order the rest of it is, and which of its parts
/// are inverted.
#[derive(Debug)]
pub(crate) struct SecurityPlus2;

/// Of each half.
const BITS: u8 = 62;
const HALF: u32 = 250;
const LENGTHS: Lengths = Lengths { half: HALF, tolerance: 110, end: 1110 };
const SENT: Sent = Sent { bits: BITS as u32, half: HALF, one: Level::Low, silence: 68_000 };
/// How long the silence before each half is when it is heard.
const SILENCE: u32 = 65_000;
const SILENCE_TOLERANCE: u32 = 11_000;
const HEADER: u64 = 0x3C00_0000_0000;
const HEADER_MASK: u64 = 0xFFFF_3C00_0000_0000;
const SECOND: u64 = 0x100_0000_0000;
const WHICH_MASK: u64 = 0x300_0000_0000;
const COUNTER_BITS: u32 = 28;
const LAST_COUNTER: u32 = (1 << COUNTER_BITS) - 1;
/// The counter starts here when it is over, and in a new remote. Nobody has seen a lower one.
const FIRST_COUNTER: u32 = 0xE50_0000;

/// What a digit counts in the number that the counter is: those of the first four digits of a half together, of the
/// next four, and of the last one.
const WEIGHTS: [[u32; 3]; 2] = [[1, 3_u32.pow(8), 3_u32.pow(16)], [3_u32.pow(4), 3_u32.pow(12), 3_u32.pow(17)]];

/// Where on the air the three parts of a half are, by its first two digits.
const PLACES: [[usize; 3]; 9] =
    [[0, 2, 1], [1, 2, 0], [0, 1, 2], [2, 0, 1], [1, 0, 2], [2, 1, 0], [2, 0, 1], [2, 1, 0], [0, 1, 2]];
/// Which of them are inverted there, by the next two. The first one is the highest bit.
const INVERTED: [u8; 9] = [0b110, 0b010, 0b001, 0b111, 0b101, 0b011, 0b100, 0b000, 0b101];

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    halves: Halves,
    /// The first half, when it was the last thing that ended and no long silence came after it.
    first: LongBits,
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let start = Self { halves: Halves::from(Manchester::BETWEEN_BITS), ..Self::default() };
        if !self.halves.is_reading() {
            if pulse.level() == Level::Low && pulse.is_near(SILENCE, SILENCE_TOLERANCE) {
                *self = start;
            }
            return None;
        }
        let bits = self.halves.hear(pulse, &LENGTHS)?;
        // Whatever ended here, the half before it belongs to nothing that comes later.
        let first = core::mem::replace(self, start).first;
        let half = bits.number();
        if bits.count() != BITS || half & HEADER_MASK != HEADER {
            return None;
        }
        match half & WHICH_MASK {
            0 if pulse.length() < SILENCE + SILENCE_TOLERANCE => self.first = bits,
            SECOND if first.count() == BITS => {
                let first = Extra::FirstHalf(first.number());
                return Some(Code::heard(Protocol::SecurityPlus2, BITS.into(), half).with(first));
            }
            _ => {}
        }
        None
    }

    /// Another protocol may find something in the silence between the halves, and that does not end this code.
    fn reset(&mut self) {}
}

/// Reads digits from 0 to 2 that have two bits each. None when one of them is 3.
fn from_pairs(pairs: u32, count: u32) -> Option<u32> {
    (0..count).rev().try_fold(0, |number, at| match pairs >> (2 * at) & 3 {
        3 => None,
        digit => Some(number * 3 + digit),
    })
}

fn to_pairs(number: u32, count: u32) -> u32 {
    (0..count).rev().fold(0, |pairs, at| pairs << 2 | (number / 3_u32.pow(at) % 3))
}

/// The three parts of ten bits each, which come in turns.
fn invert(parts: &mut [u32; 3], which: u8) {
    for (at, part) in parts.iter_mut().enumerate() {
        if which << at & 0b100 != 0 {
            *part ^= 0x3FF;
        }
    }
}

/// What a half adds to the counter, and its twenty bits that stay the same.
fn read_half(half: u64, weights: [u32; 3]) -> Option<(u32, u32)> {
    let first = from_pairs((half >> 30) as u32 & 0xFF, 4)?;
    let mut parts = [0_u32; 3];
    for at in 0..30 {
        parts[at % 3] = parts[at % 3] << 1 | (half >> (29 - at)) as u32 & 1;
    }
    invert(&mut parts, INVERTED[(first % 9) as usize]);
    let [high, low, digits] = PLACES[(first / 9) as usize].map(|place| parts[place]);
    let digits = [first, from_pairs(digits >> 2, 4)?, from_pairs(digits & 3, 1)?];
    let counter = digits.iter().zip(weights).map(|(digits, weight)| digits * weight).sum();
    Some((counter, high << 10 | low))
}

fn make_half(counter: u32, fixed: u32, weights: [u32; 3]) -> u64 {
    let [first, next, last] = weights.map(|weight| counter / weight);
    let first = first % 81;
    let digits = to_pairs(next, 4) << 2 | to_pairs(last, 1);
    let mut parts = [0; 3];
    for (place, part) in PLACES[(first / 9) as usize].into_iter().zip([fixed >> 10 & 0x3FF, fixed & 0x3FF, digits]) {
        parts[place] = part;
    }
    invert(&mut parts, INVERTED[(first % 9) as usize]);
    let said = (0..30).fold(0, |said, at| said << 1 | u64::from(parts[at % 3] >> (9 - at / 3) & 1));
    HEADER | u64::from(to_pairs(first, 4)) << 30 | said
}

impl Kind for SecurityPlus2 {
    type Listener = Ears;
    type Frame = [u64; 2];

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Some(Remote { serial, button, counter }) = Self::remote(code, secret) {
            tell(Fact::Serial(serial));
            tell(Fact::Button(button, None));
            counter.map(Fact::Counter).into_iter().for_each(tell);
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let Extra::FirstHalf(first) = code.extra() else { return None };
        let (first, fixed) = read_half(*first, WEIGHTS[0])?;
        let (second, rest) = read_half(code.key(), WEIGHTS[1])?;
        let counter = Some(first + second).filter(|counter| *counter <= LAST_COUNTER)?;
        Some(Remote {
            serial: (fixed << 20 | rest).into(),
            button: (fixed >> 12) as u8,
            counter: Some(bits::reversed(counter.into(), COUNTER_BITS) as u32),
        })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let counter = bits::reversed((remote.counter.unwrap_or(0) & LAST_COUNTER).into(), COUNTER_BITS) as u32;
        let serial = remote.serial as u32;
        let first = make_half(counter, u32::from(remote.button) << 12 | serial >> 20, WEIGHTS[0]);
        let second = SECOND | make_half(counter, serial, WEIGHTS[1]);
        Ok(code.with_key(second).with(Extra::FirstHalf(first)))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        other_button(button, key, &[0x80, 0x81, 0xE2, 0x78], 0x68)
    }

    fn count(counter: u32, press: &Press) -> u32 {
        const NEARLY_LAST: u32 = LAST_COUNTER - 1;
        let next = match press.step {
            Step::By(_) if counter == 0 => FIRST_COUNTER,
            Step::By(step) => counter.wrapping_add_signed(step),
            Step::AroundZero if (FIRST_COUNTER..NEARLY_LAST).contains(&counter) => NEARLY_LAST,
            Step::AroundZero => counter + 1,
        };
        if next > LAST_COUNTER { FIRST_COUNTER } else { next }
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then(|| Code::heard(Protocol::SecurityPlus2, bits, 0).with(Extra::FirstHalf(0)))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<[u64; 2], Refused> {
        match code.extra() {
            Extra::FirstHalf(first) => Ok([*first, code.key()]),
            _ => Err(Refused::CannotBeSent),
        }
    }

    fn pulse(halves: &[u64; 2], at: u32) -> Option<Pulse> {
        SENT.pulse(*halves.get((at / SENT.pulses()) as usize)?, at % SENT.pulses())
    }
}
