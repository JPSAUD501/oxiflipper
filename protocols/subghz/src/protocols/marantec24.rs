// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Remote, Secret};

/// A remote from China that says it is one of Marantec, and is not.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Marantec24;

const SHORT: u32 = 800;
const LONG: u32 = 1600;
const TOLERANCE: u32 = 200;
const GAP: Window = Window::near(LONG * 9, TOLERANCE * 6);
const SENT: Sent = Sent {
    head: &[Pulse::low(LONG * 9)],
    zero: [Pulse::high(LONG), Pulse::low(SHORT * 3)],
    one: [Pulse::high(SHORT), Pulse::low(LONG * 2)],
    last: Some(Pulse::low(LONG * 9 + SHORT)),
    rounds: 4,
    ..Sent::ONCE
};

impl Paired for Marantec24 {
    const PROTOCOL: Protocol = Protocol::Marantec24;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(LONG, TOLERANCE), Window::near(SHORT * 3, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(LONG * 2, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Marantec24 {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 24
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Some(remote) = Self::remote(code, secret) {
            tell(Fact::Serial(remote.serial));
            tell(Fact::Button(remote.button, None));
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: code.key() >> 4 & 0xF_FFFF, button: code.key() as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        Ok(code.with_key((remote.serial & 0xF_FFFF) << 4 | u64::from(remote.button & 0xF)))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Marantec24, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
