// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Bits, Kind, Listener};
use crate::sender::Find;
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// Dickert's MAHS remotes, with ten switches inside for the person and eight that were set where it was made. Each has
/// three positions, and is two bits of the code.
#[derive(Debug)]
pub(crate) struct DickertMahs;

const SHORT: u32 = 400;
const LONG: u32 = 800;
const TOLERANCE: u32 = 100;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    bits: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// After the silence before a code.
    Start,
    Low,
    /// With the length of the low pulse before it.
    High(u32),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_short = pulse.is_near(SHORT, TOLERANCE);
        match (self.step, pulse.level()) {
            (Step::Start, Level::High) if is_short => self.step = Step::Low,
            (Step::Low, Level::Low) if is_short || pulse.is_near(LONG, TOLERANCE) => {
                self.step = Step::High(pulse.length());
            }
            // The high one may be off by more, when the low one makes up for it.
            (Step::High(low), Level::High) if pulse.is_near(SHORT + LONG - low, TOLERANCE) => {
                self.bits.push(low > (SHORT + LONG) / 2);
                self.step = Step::Low;
            }
            _ => {
                let bits = core::mem::take(self).bits;
                if pulse.level() == Level::Low && pulse.is_near(LONG * 50, TOLERANCE * 70) {
                    self.step = Step::Start;
                }
                let count = bits.count().into();
                return DickertMahs::fits(count).then(|| Code::heard(Protocol::DickertMahs, count, bits.number()));
            }
        }
        None
    }
}

/// The last so many switches of a key.
fn switches(count: u8, key: u64) -> Switches {
    let mut switches = Switches { count, on: 0, middle: 0, off: 0 };
    for switch in 0..count {
        let row = match key >> (2 * (count - 1 - switch)) & 3 {
            0 => &mut switches.off,
            1 => &mut switches.middle,
            3 => &mut switches.on,
            _ => continue,
        };
        *row |= 1 << switch;
    }
    switches
}

impl Kind for DickertMahs {
    type Listener = Ears;
    type Frame = Code;

    /// The remotes that are known have 36, and upstream takes longer codes too.
    fn fits(bits: u16) -> bool {
        (36..=64).contains(&bits)
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Switches(switches(10, code.key() >> 16)));
        tell(Fact::FactorySwitches(switches(8, code.key())));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.pulses(&[Pulse::low(SHORT * 112), Pulse::high(SHORT)]).or_else(|| {
            let zero = [Pulse::low(SHORT), Pulse::high(LONG)];
            find.pairs(code.key(), code.bits().into(), zero, [Pulse::low(LONG), Pulse::high(SHORT)])
        })
    }
}
