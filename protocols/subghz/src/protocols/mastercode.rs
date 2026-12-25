// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// A remote with eight switches of three positions.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Mastercode;

const SHORT: u32 = 1072;
const LONG: u32 = 2145;
const TOLERANCE: u32 = 150;
const GAP: Window = Window::near(SHORT * 15, TOLERANCE * 15);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::low(SHORT * 13)],
    ..Sent::ONCE
};

impl Paired for Mastercode {
    const PROTOCOL: Protocol = Protocol::Mastercode;
    const GOES_ON: bool = true;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 8)],
        // What is short enough for a 0 is no 1, although the tolerance would allow both.
        one: [Window::between(SHORT + TOLERANCE, LONG + TOLERANCE * 8 - 1), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Mastercode {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 36
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key() as u32;
        tell(Fact::Button((key >> 2) as u8 & 3, None));
        // The first switch comes last.
        let pairs = (2..10).fold(0, |pairs, pair| pairs << 2 | key >> (pair * 2) & 3);
        tell(Fact::Switches(Switches::three(8, pairs)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
