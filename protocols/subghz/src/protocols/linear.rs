// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::Kind;
use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Remote, Secret, Switches};

/// A garage remote with ten switches.
///
/// Upstream took a 1 for a 0 when it wrote this down. The files have it that way, and so do we, but what a person sees
/// is what the switches say.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Linear;

const BITS: u16 = 10;
const SHORT: u32 = 500;
const LONG: u32 = 1500;
const TOLERANCE: u32 = 350;
/// The silence may be off by the whole tolerance here.
const GAP: Window = Window::near(SHORT * 42, TOLERANCE * 15 + 1);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::low(SHORT * 41)],
    ..Sent::ONCE
};

impl Paired for Linear {
    const PROTOCOL: Protocol = Protocol::Linear;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Linear {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Switches(Switches::two(BITS as u8, bits::reversed(!code.key() & 0x3FF, BITS.into()) as u16)));
    }

    /// The serial is what the switches say.
    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: !code.key() & 0x3FF, button: 0, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        Ok(code.with_key(!remote.serial & 0x3FF))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Linear, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
