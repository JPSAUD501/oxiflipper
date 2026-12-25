// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Kind, Listener};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Pace, Protocol, Refused, Secret};

/// Wireless switches and doorbells.
///
/// The low pulse of the first bit cannot be told from the silence before it, so only its high one counts.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Legrand;

const BITS: u8 = 18;
const SHORT: u32 = 375;
const LONG: u32 = 1125;
const TOLERANCE: u32 = 150;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    count: u8,
    bits: u32,
    /// How long the code was until now. It says how fast the chip is.
    length: u32,
    /// The code before this one. One alone could be noise, so it has to come twice.
    last: u32,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    First,
    Low,
    /// With whether the low pulse before it was short.
    High(bool),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_short = pulse.is_near(SHORT, TOLERANCE);
        let is_long = pulse.is_near(LONG, TOLERANCE * 3);
        let is_low = pulse.level() == Level::Low;
        let length = match self.step {
            Step::First if is_short => pulse.length() * 4,
            Step::First => pulse.length() / 3 * 4,
            _ => pulse.length(),
        };
        self.length = self.length.saturating_add(length);
        match self.step {
            Step::Low if is_short || is_long => self.step = Step::High(is_short),
            // A long high pulse is a 1. In all but the first bit the low one before it has to be the other way.
            Step::First if is_short || is_long => self.push(is_long),
            Step::High(was_short) if is_long && was_short || is_short && !was_short => self.push(is_long),
            _ if is_low && pulse.is_near(SHORT * 16, TOLERANCE * 8) => {
                *self = Self { step: Step::First, last: self.last, ..Self::default() };
            }
            _ => self.step = Step::Waiting,
        }
        if self.count < BITS {
            return None;
        }
        let pace = Pace { pulse: self.length / (u32::from(BITS) * 4), guard: None };
        let is_same = self.last == self.bits && self.bits != 0;
        *self = Self { last: self.bits, ..Self::default() };
        is_same.then(|| Code::heard(Protocol::Legrand, BITS.into(), self.last.into()).with(Extra::Pace(pace)))
    }
}

impl Ears {
    fn push(&mut self, bit: bool) {
        self.bits = self.bits << 1 | u32::from(bit);
        self.count += 1;
        self.step = Step::Low;
    }
}

impl Kind for Legrand {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Extra::Pace(pace) = code.extra() {
            tell(Fact::Pulse(pace.pulse));
        }
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let Extra::Pace(Pace { pulse: short, .. }) = *code.extra() else { return None };
        let long = short.saturating_mul(3);
        let is_one = code.key() >> (BITS - 1) & 1 == 1;
        let mut find = Find(at);
        find.pulses(&[Pulse::low(short.saturating_mul(16)), Pulse::high(if is_one { long } else { short })]).or_else(
            || {
                let zero = [Pulse::low(long), Pulse::high(short)];
                find.pairs(code.key(), u32::from(BITS) - 1, zero, [Pulse::low(short), Pulse::high(long)])
            },
        )
    }
}
