// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// A remote with ten switches, on FM.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ansonic;

const SHORT: u32 = 555;
const LONG: u32 = 1111;
const TOLERANCE: u32 = 120;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 35), Pulse::high(SHORT)],
    zero: [Pulse::low(LONG), Pulse::high(SHORT)],
    one: [Pulse::low(SHORT), Pulse::high(LONG)],
    ..Sent::ONCE
};

impl Paired for Ansonic {
    const PROTOCOL: Protocol = Protocol::Ansonic;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 35, TOLERANCE * 35), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        end: End::First(Window::from(SHORT * 4)),
    };
}

impl Kind for Ansonic {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 12
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key() as u32;
        tell(Fact::Button((key >> 1 & 3) as u8, None));
        // The button sits between the eighth switch and the last two, which come the other way around.
        let switches =
            bits::reversed((key >> 4 & 0xFF).into(), 8) as u16 | (key as u16 & 1) << 8 | (key as u16 & 8) << 6;
        tell(Fact::Switches(Switches::two(10, switches)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
