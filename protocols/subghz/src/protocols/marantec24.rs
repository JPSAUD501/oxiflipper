// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use super::{Kind, tell_remote};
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

    fn facts(_code: &Code, _secret: &Secret, remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        if let Some(remote) = remote {
            tell_remote(remote, None, tell);
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: code.key() >> 4 & 0xF_FFFF, button: code.key() as u8 & 0xF, counter: None })
    }

    fn make(code: &mut Code, remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        code.set_key((remote.serial & 0xF_FFFF) << 4 | u64::from(remote.button & 0xF));
        Ok(())
    }

    fn blank(_code: &mut Code) -> Result<(), Refused> {
        Ok(())
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
