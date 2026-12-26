// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse, Width};

use super::{Bits, Kind, Listener};
use crate::sender::Find;
use crate::{Action, Channel, Code, Fact, Protocol, Refused, Secret};

/// A motor for blinds.
///
/// The code comes eight times without a break, so there is nothing to start from: the last 64 bits are a code when all of
/// its checks are right. A 1 is a high half and a low one.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct PowerSmart;

const BITS: u8 = 64;
const HALF: u32 = 225;
const WHOLE: u32 = 450;
const TOLERANCE: u32 = 100;
const ROUNDS: u32 = 8;
const SILENCE: u32 = WHOLE * 1111;

/// `FD xx xx yy AA zz zz ww`, where z is x with every bit turned around, and w is y turned around, less one.
fn is_code(key: u64) -> bool {
    let [start, first @ .., middle, third, fourth, last] = key.to_be_bytes();
    let [first, second, more] = first;
    (start, middle) == (0xFD, 0xAA) && [third, fourth] == [!first, !second] && (!last).wrapping_sub(1) == more
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ears {
    is_waiting: bool,
    halves: Manchester,
    bits: Bits,
}

impl Default for Ears {
    fn default() -> Self {
        Self { is_waiting: true, halves: Manchester::INSIDE_BIT, bits: Bits::EMPTY }
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let width = if pulse.is_near(HALF, TOLERANCE) {
            Width::Half
        } else if pulse.is_near(WHOLE, TOLERANCE * 2) {
            Width::Whole
        } else {
            self.reset();
            return None;
        };
        // The first bit is a 1, so what is high before anything else is the first half of it.
        if self.is_waiting && pulse.level() == Level::High {
            return None;
        }
        self.is_waiting = false;
        match self.halves.feed(pulse.level(), width) {
            Ok(Some(first)) => self.bits.push(first == Level::High),
            Ok(None) => {}
            // It was the second half of one bit and the first half of the next, so now we know where the bits are.
            Err(_) => *self = Self { is_waiting: false, ..Self::default() },
        }
        let key = self.bits.number();
        if !is_code(key) {
            return None;
        }
        self.reset();
        Some(Code::heard(Protocol::PowerSmart, BITS.into(), key))
    }
}

impl Kind for PowerSmart {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Serial(key >> 33 & 0x3F_FF00 | key >> 32 & 0xFF));
        let button = (key >> 54) as u8 & 2 | (key >> 40) as u8 & 1;
        let action = [None, Some(Action::Down), Some(Action::Up), Some(Action::Stop)][usize::from(button)];
        tell(Fact::Button(button, action));
        // One bit for each, and more than one can move at once.
        let channels = (1..=6).filter(|channel| key >> (48 + channel) & 1 == 1);
        channels.for_each(|channel| tell(Fact::Channel(Channel::Number(channel))));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let round = u32::from(BITS) * 2;
        if at < ROUNDS * round {
            return Find(at % round).halves(code.key(), BITS.into(), HALF, Level::High);
        }
        // The low half at the end is part of it.
        let last = if code.key() & 1 == 1 { HALF } else { 0 };
        Find(at - ROUNDS * round).pulses(&[Pulse::low(SILENCE - last)])
    }
}
