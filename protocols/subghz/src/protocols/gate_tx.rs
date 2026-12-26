// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Protocol, Refused, Remote, Secret};

/// A gate remote that sends its numbers with the lowest bit first.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct GateTx;

const SHORT: u32 = 350;
const LONG: u32 = 700;
const TOLERANCE: u32 = 100;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 49), Pulse::high(LONG)],
    zero: [Pulse::low(SHORT), Pulse::high(LONG)],
    one: [Pulse::low(LONG), Pulse::high(SHORT)],
    ..Sent::ONCE
};

impl Paired for GateTx {
    const PROTOCOL: Protocol = Protocol::GateTx;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 47, TOLERANCE * 47), Window::near(LONG, TOLERANCE * 3)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 10 + TOLERANCE)),
    };
}

impl Kind for GateTx {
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
        let number = code.reversed();
        let serial = (number & 0xFF) << 12 | (number >> 8 & 0xFF) << 4 | number >> 20 & 0xF;
        Some(Remote { serial, button: (number >> 16) as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let Remote { serial, button, .. } = remote;
        let number =
            (serial & 0xF) << 20 | u64::from(button & 0xF) << 16 | (serial >> 4 & 0xFF) << 8 | serial >> 12 & 0xFF;
        Ok(code.with_key(bits::reversed(number, 24)))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::GateTx, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
