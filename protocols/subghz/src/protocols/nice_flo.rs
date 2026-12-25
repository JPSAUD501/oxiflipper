// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Protocol, Refused, Remote, Secret};

/// The gate remotes of Nice that always send the same.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct NiceFlo;

const SHORT: u32 = 700;
const LONG: u32 = 1400;
const TOLERANCE: u32 = 200;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 36), Pulse::high(SHORT)],
    zero: [Pulse::low(SHORT), Pulse::high(LONG)],
    one: [Pulse::low(LONG), Pulse::high(SHORT)],
    ..Sent::ONCE
};

impl Paired for NiceFlo {
    const PROTOCOL: Protocol = Protocol::NiceFlo;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 36, TOLERANCE * 36), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 4)),
    };
}

impl Kind for NiceFlo {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        matches!(bits, 12..=24)
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: code.key() >> 4, button: code.key() as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let key = remote.serial << 4 | u64::from(remote.button & 0xF);
        Ok(code.with_key(key & u64::MAX >> (64 - u32::from(code.bits()))))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::NiceFlo, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
