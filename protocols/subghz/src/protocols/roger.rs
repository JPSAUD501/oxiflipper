// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Fact, Key, Protocol, Refused, Remote, Secret};

/// A gate remote that says its button twice, or has one of two other bytes in the place of the second time.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Roger;

const SHORT: u32 = 500;
const LONG: u32 = 1000;
const TOLERANCE: u32 = 270;
const GAP: Window = Window::near(SHORT * 19, TOLERANCE * 5);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(SHORT * 19)),
    ..Sent::ONCE
};

impl Paired for Roger {
    const PROTOCOL: Protocol = Protocol::Roger;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Roger {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 28
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(remote) = Self::remote(code, secret) else { return };
        tell(Fact::Serial(remote.serial));
        tell(Fact::Command((code.key() & 0xFF) as u16));
        tell(Fact::Button(remote.button, None));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let key = code.key();
        Some(Remote { serial: key >> 12 & 0xFFFF, button: (key >> 8) as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let last = code.key() as u8;
        let old = Self::remote(code, secret).map(|remote| remote.button);
        let last = match (last, remote.button) {
            (last, button) if old == Some(button) => last,
            (last, button) if old == Some(last) => button,
            (0x23, 1) => 0x20,
            (0x20, 2) => 0x23,
            // Nobody has seen what the other buttons of such a remote send.
            _ => return Err(Refused::NoSuchButton),
        };
        let button = u64::from(remote.button & 0xF);
        Ok(code.with_key((remote.serial & 0xFFFF) << 12 | button << 8 | u64::from(last)))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        self::button(button, key)
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Roger, bits, 0x101)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}

/// For a remote whose four buttons are a bit each.
pub(super) fn button(button: u8, key: Key) -> Option<u8> {
    let [up, down, left] = match button {
        1 => [2, 4, 8],
        2 => [1, 4, 8],
        4 => [1, 2, 8],
        8 => [1, 4, 2],
        _ => return None,
    };
    match key {
        Key::Up => Some(up),
        Key::Down => Some(down),
        Key::Left => Some(left),
        Key::Ok | Key::Right => None,
    }
}
