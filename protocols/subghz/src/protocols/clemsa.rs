// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// A remote with eight switches of three positions.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Clemsa;

const SHORT: u32 = 385;
const LONG: u32 = 2695;
const TOLERANCE: u32 = 150;
const GAP: Window = Window::near(SHORT * 51, TOLERANCE * 25);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::low(LONG * 7)],
    ..Sent::ONCE
};

impl Paired for Clemsa {
    const PROTOCOL: Protocol = Protocol::Clemsa;
    const GOES_ON: bool = true;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Clemsa {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 18
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Button(code.key() as u8 & 3, None));
        tell(Fact::Switches(Switches::three(8, code.key() as u32 >> 2)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
