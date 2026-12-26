// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret};

/// A lamp with a remote.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Feron;

const SHORT: u32 = 350;
const LONG: u32 = 750;
const TOLERANCE: u32 = 150;
/// The last low pulse is of this length whatever bit it belongs to, and a high one follows it.
const END: u32 = 500;
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(END)),
    tail: &[Pulse::high(END), Pulse::low(LONG * 6)],
    ..Sent::ONCE
};

impl Paired for Feron {
    const PROTOCOL: Protocol = Protocol::Feron;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(LONG * 6, TOLERANCE * 4)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(Window::near(END, TOLERANCE)),
    };
}

impl Kind for Feron {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 32
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Serial(code.key() >> 16));
        tell(Fact::Command(code.key() as u16));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
