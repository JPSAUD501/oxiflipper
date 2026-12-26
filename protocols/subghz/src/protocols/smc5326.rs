// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{EarsForTwo, End, Paired, Repeated, Shape, Window};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Pace, Protocol, Refused, Secret, Switches};

/// The chip SMC5326: eight switches of three positions and four buttons, as fast as a resistor says.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Smc5326;

const BITS: u16 = 25;
const SHORT: u32 = 300;
const LONG: u32 = 900;
const TOLERANCE: u32 = 200;

impl Paired for Smc5326 {
    const PROTOCOL: Protocol = Protocol::Smc5326;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 24, TOLERANCE * 12)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::Stop(Window::from(LONG * 2)),
    };
}

impl Repeated for Smc5326 {
    fn timed(code: Code, length: u32, _silence: u32) -> Code {
        code.with(Extra::Pace(Pace { pulse: length / (u32::from(BITS) * 4 + 1), guard: None }))
    }
}

impl Kind for Smc5326 {
    type Listener = EarsForTwo<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key() as u32;
        tell(Fact::Switches(Switches::three(8, key >> 9)));
        // Two bits for each, which are both 1 when it is down.
        let is_down = |button: &u32| key >> (7 - button * 2) & 3 == 3;
        tell(Fact::Buttons((0..4).filter(is_down).fold(0, |buttons, button| buttons | 1 << button)));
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
        let mut find = Find(at);
        let zero = [Pulse::high(short), Pulse::low(long)];
        find.pairs(code.key(), BITS.into(), zero, [Pulse::high(long), Pulse::low(short)])
            .or_else(|| find.pulses(&[Pulse::high(short), Pulse::low(short.saturating_mul(25))]))
    }
}
