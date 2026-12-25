// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Remote, Secret, Switches};

/// A remote with nine switches of three positions, and nothing else.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Bett;

const BITS: u16 = 18;
const SHORT: u32 = 340;
const LONG: u32 = 2000;
const TOLERANCE: u32 = 150;
const GAP: Window = Window::near(SHORT * 44, TOLERANCE * 15);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::low(LONG * 7)],
    ..Sent::ONCE
};

impl Paired for Bett {
    const PROTOCOL: Protocol = Protocol::Bett;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Bett {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Switches(Switches::three(9, code.key() as u32)));
    }

    /// The serial is what the switches say.
    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: code.key() & 0x3_FFFF, button: 0, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        Ok(code.with_key(remote.serial & 0x3_FFFF))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Bett, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
