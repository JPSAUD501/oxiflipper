// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::Kind;
use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Secret, Switches};

/// A remote with ten switches.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Doitrand;

const SHORT: u32 = 400;
const LONG: u32 = 1100;
const TOLERANCE: u32 = 150;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 62), Pulse::high(SHORT * 2 - 100)],
    zero: [Pulse::low(SHORT), Pulse::high(LONG)],
    one: [Pulse::low(LONG), Pulse::high(SHORT)],
    ..Sent::ONCE
};

impl Paired for Doitrand {
    const PROTOCOL: Protocol = Protocol::Doitrand;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 62, TOLERANCE * 30), Window::near(SHORT * 2, TOLERANCE * 3)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 10 + TOLERANCE)),
    };
}

impl Kind for Doitrand {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 37
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Button((key >> 18) as u8 & 3, None));
        // The next four are the bits from 32 down to 29, and the four after them those from 36 down to 33.
        let first = (key >> 24 | key >> 15) & 1;
        let switches = first
            | bits::reversed(key >> 29 & 0xF, 4) << 1
            | bits::reversed(key >> 33 & 0xF, 4) << 5
            | (key >> 25 & 1) << 9;
        tell(Fact::Switches(Switches::two(10, switches as u16)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
