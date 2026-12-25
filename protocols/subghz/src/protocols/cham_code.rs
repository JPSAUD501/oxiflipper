// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::{Kind, Listener};
use crate::sender::Find;
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// The old garage remotes of Chamberlain, with 7, 8 or 9 switches.
///
/// A switch is a low and a high pulse that last four milliseconds together. A third pair of them, the mark, stands
/// between the switches, and where it stands says how many there are.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct ChamCode;

const UNIT: u32 = 1000;
const TOLERANCE: u32 = 200;
const ZERO: [Pulse; 2] = [Pulse::low(UNIT), Pulse::high(UNIT * 3)];
const ONE: [Pulse; 2] = [Pulse::low(UNIT * 2), Pulse::high(UNIT * 2)];
const MARK: [Pulse; 2] = [Pulse::low(UNIT * 3), Pulse::high(UNIT)];

/// The pairs of a code after its first high pulse. The last one is the lowest bit.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Pairs {
    count: u8,
    marks: u16,
    ones: u16,
}

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    pairs: Pairs,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    Start,
    Low,
    /// With the length of the low pulse before it.
    High(u16),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        self.step = match self.step {
            Step::Start if pulse.is_near(UNIT, TOLERANCE) => {
                self.pairs = Pairs::default();
                Step::Low
            }
            Step::Low if pulse.length() <= UNIT * 5 => Step::High(pulse.length() as u16),
            Step::Low => {
                let code = self.pairs.code();
                self.step = if code.is_some() { Step::Waiting } else { Step::Start };
                return code;
            }
            Step::High(low) => {
                let is = |pair: [Pulse; 2]| {
                    pair[0].is_near(low.into(), TOLERANCE) && pulse.is_near(pair[1].length(), TOLERANCE)
                };
                let (is_mark, is_one) = (is(MARK), is(ONE));
                if (is_mark || is_one || is(ZERO)) && self.pairs.count < 10 {
                    self.pairs.push(is_mark, is_one);
                    Step::Low
                } else {
                    Step::Waiting
                }
            }
            _ if pulse.level() == Level::Low && pulse.is_near(UNIT * 39, TOLERANCE * 20) => Step::Start,
            _ => Step::Waiting,
        };
        None
    }
}

impl Pairs {
    fn push(&mut self, is_mark: bool, is_one: bool) {
        self.count += 1;
        self.marks = self.marks << 1 | u16::from(is_mark);
        self.ones = self.ones << 1 | u16::from(is_one);
    }

    fn code(self) -> Option<Code> {
        let ones = self.ones;
        let (bits, key) = match (self.count, self.marks) {
            (10, 0b1101) => (7, ones >> 4 << 1 | ones >> 1 & 1),
            // The sixth of eight switches does nothing, and has a 0 in the key.
            (9, 0b1001) => (8, ones >> 4 << 3 | ones >> 1 & 3),
            (10, 0b1) => (9, ones >> 1),
            _ => return None,
        };
        Some(Code::heard(Protocol::ChamCode, bits, key.into()))
    }

    fn of(code: &Code) -> Self {
        let key = code.key() as u16;
        match code.bits() {
            7 => Self { count: 10, marks: 0b1101, ones: (key >> 1 & 0x3F) << 4 | (key & 1) << 1 },
            8 => Self { count: 9, marks: 0b1001, ones: (key >> 3 & 0x1F) << 4 | (key & 3) << 1 },
            _ => Self { count: 10, marks: 0b1, ones: (key & 0x1FF) << 1 },
        }
    }
}

impl Kind for ChamCode {
    type Listener = Ears;
    type Frame = Pairs;

    fn fits(bits: u16) -> bool {
        matches!(bits, 7..=9)
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Switches(match code.bits() {
            7 => Switches::two(7, bits::reversed(key & 0x7F, 7) as u16),
            8 => {
                let all = Switches::two(8, (bits::reversed(key >> 3 & 0x1F, 5) | (key & 3) << 6) as u16);
                Switches { off: all.off & !(1 << 5), ..all }
            }
            _ => Switches::two(9, (bits::reversed(key >> 3 & 0x3F, 6) | (key & 7) << 6) as u16),
        }));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Pairs, Refused> {
        Ok(Pairs::of(code))
    }

    fn pulse(pairs: &Pairs, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.pulses(&[Pulse::low(UNIT * 39), Pulse::high(UNIT)]).or_else(|| {
            let place = u32::from(pairs.count).checked_sub(find.0 / 2 + 1)?;
            let is_set = |bits: u16| bits >> place & 1 == 1;
            let pair = if is_set(pairs.marks) {
                MARK
            } else if is_set(pairs.ones) {
                ONE
            } else {
                ZERO
            };
            pair.get((find.0 % 2) as usize).copied()
        })
    }
}
