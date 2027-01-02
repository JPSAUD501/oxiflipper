// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Encoder, Level, Pulse};

use crate::protocols;
use crate::{Code, Refused, Secret};

/// The pulses of a code. [`Repeat`](oxiflipper_signal::Repeat) sends it again for as long as a key is held.
///
/// It only knows where it is, and works out each pulse when it is asked for, so a long code takes no more memory than a
/// short one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sender {
    code: Code,
    at: u32,
}

impl Sender {
    pub fn new(code: &Code, secret: &Secret) -> Result<Self, Refused> {
        if !code.protocol().can_be_sent() {
            return Err(Refused::CannotBeSent);
        }
        let mut sender = Self { code: *code, at: 0 };
        protocols::ready(&mut sender.code, secret)?;
        Ok(sender)
    }
}

impl Iterator for Sender {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let pulse = protocols::pulse(&self.code, self.at)?;
        self.at += 1;
        Some(pulse)
    }
}

impl Encoder for Sender {
    /// These remotes have no short way to say that a button is still held.
    fn again(&mut self) {
        self.at = 0;
    }
}

/// Looks for the pulse at a place, in one part of a code after the other. A part that ends before that place gives
/// none, and the next one starts where it ended.
///
/// ```text
/// let mut find = Find(at);
/// find.pulses(&[Pulse::high(400), Pulse::low(4000)])
///     .or_else(|| find.pairs(code.key(), 24, ZERO, ONE))
///     .or_else(|| find.pulses(&[Pulse::high(400), Pulse::low(16_000)]))
/// ```
#[derive(Debug)]
pub(crate) struct Find(pub u32);

impl Find {
    pub fn pulses(&mut self, pulses: &[Pulse]) -> Option<Pulse> {
        self.times(1, pulses)
    }

    /// These pulses some times in a row.
    pub fn times(&mut self, count: u32, pulses: &[Pulse]) -> Option<Pulse> {
        let length = pulses.len() as u32;
        let Some(after) = self.0.checked_sub(count * length) else {
            return pulses.get((self.0 % length) as usize).copied();
        };
        self.0 = after;
        None
    }

    /// The lowest bits of a number, the highest of them first, where each is two pulses.
    pub fn pairs(&mut self, number: u64, bits: u32, zero: [Pulse; 2], one: [Pulse; 2]) -> Option<Pulse> {
        let Some(after) = self.0.checked_sub(bits * 2) else {
            let is_one = number >> (bits - 1 - self.0 / 2) & 1 == 1;
            return (if is_one { one } else { zero }).get((self.0 % 2) as usize).copied();
        };
        self.0 = after;
        None
    }

    /// Bits as [`Manchester`](oxiflipper_signal::Manchester) reads them: two halves of the same length, where a 1
    /// starts with this level.
    pub fn halves(&mut self, number: u64, bits: u32, half: u32, one: Level) -> Option<Pulse> {
        let from = |first| [Pulse::new(first, half), Pulse::new(!first, half)];
        self.pairs(number, bits, from(!one), from(one))
    }
}
