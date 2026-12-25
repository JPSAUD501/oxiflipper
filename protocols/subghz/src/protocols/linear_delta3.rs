// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::Kind;
use super::fixed::{EarsForTwo, End, Paired, Repeated, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// The Delta-3 remotes of Linear, with eight switches.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct LinearDelta3;

const BITS: u16 = 8;
const SHORT: u32 = 500;
const LONG: u32 = 2000;
const TOLERANCE: u32 = 150;
const SENT: Sent = Sent {
    zero: [Pulse::high(LONG), Pulse::low(LONG)],
    one: [Pulse::high(SHORT), Pulse::low(SHORT * 7)],
    tail: &[Pulse::low(SHORT * 66)],
    ..Sent::ONCE
};

impl Paired for LinearDelta3 {
    const PROTOCOL: Protocol = Protocol::LinearDelta3;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 70, TOLERANCE * 24)],
        zero: [Window::near(LONG, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(SHORT * 7, TOLERANCE)],
        end: End::Second(Window::from(SHORT * 10)),
    };
}

impl Repeated for LinearDelta3 {}

impl Kind for LinearDelta3 {
    type Listener = EarsForTwo<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    /// A switch that is on is a 0.
    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Switches(Switches::two(BITS as u8, bits::reversed(!code.key() & 0xFF, BITS.into()) as u16)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
