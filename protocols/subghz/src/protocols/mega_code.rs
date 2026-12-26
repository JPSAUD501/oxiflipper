// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Bits, Kind, Listener};
use crate::{Code, Fact, Protocol, Refused, Secret};

/// The MegaCode remotes of Linear.
///
/// Each bit lasts 6 ms and has one pulse of 1 ms, in its last sixth for a 1 and in its third for a 0. So how long it is
/// low between two pulses depends on both bits.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct MegaCode;

const BITS: u8 = 24;
const PULSE: u32 = 1000;
const TOLERANCE: u32 = 200;
/// How much later the pulse of a 1 comes than that of a 0.
const LATER: u32 = PULSE * 3;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    bits: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// The pulse of this bit comes next.
    High(bool),
    Low,
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_low = pulse.level() == Level::Low;
        match self.step {
            Step::High(bit) if pulse.is_near(PULSE, TOLERANCE) => {
                self.bits.push(bit);
                self.step = Step::Low;
                return None;
            }
            Step::Low if pulse.length() < PULSE * 10 => {
                let was_one = self.bits.number() & 1 == 1;
                let earlier = if was_one { 0 } else { LATER };
                if pulse.is_near(PULSE * 5 + earlier, TOLERANCE * 5) {
                    self.step = Step::High(true);
                    return None;
                } else if pulse.is_near(PULSE * 2 + earlier, TOLERANCE * 2) {
                    self.step = Step::High(false);
                    return None;
                }
            }
            Step::Low if self.bits.count() == BITS => {
                let key = self.bits.number();
                self.reset();
                return Some(Code::heard(Protocol::MegaCode, BITS.into(), key));
            }
            _ => {}
        }
        // The first bit is always 1.
        let is_start = is_low && pulse.is_near(PULSE * 13, TOLERANCE * 17);
        *self = Self { step: if is_start { Step::High(true) } else { Step::Waiting }, ..Self::default() };
        None
    }
}

impl Kind for MegaCode {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key() as u32;
        if key >> 23 != 1 {
            return;
        }
        tell(Fact::Serial((key >> 3 & 0xFFFF).into()));
        tell(Fact::Facility((key >> 19) as u8 & 0xF));
        tell(Fact::Button(key as u8 & 7, None));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let bits = u32::from(BITS);
        let is_one = |place: u32| code.key() >> (bits - 1 - place) & 1 == 1;
        if at == 0 {
            return Some(Pulse::low(if is_one(bits - 1) { PULSE * 11 } else { PULSE * 14 }));
        }
        let place = (at - 1) / 2;
        match at % 2 {
            1 if place < bits => Some(Pulse::high(PULSE)),
            0 if place + 1 < bits => {
                let rest = if is_one(place) { 0 } else { LATER };
                Some(Pulse::low(PULSE * 2 + rest + if is_one(place + 1) { LATER } else { 0 }))
            }
            _ => None,
        }
    }
}
