// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Action, Code, Fact, Key, Press, Protocol, Refused, Remote, Secret, Step};

/// A fan with a remote that counts to 15.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Hay21;

const SHORT: u32 = 300;
const LONG: u32 = 700;
const TOLERANCE: u32 = 150;
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(LONG * 6)),
    ..Sent::ONCE
};

impl Paired for Hay21 {
    const PROTOCOL: Protocol = Protocol::Hay21;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(LONG * 6, TOLERANCE * 3)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(Window::near(LONG * 6, TOLERANCE * 2)),
    };
}

impl Kind for Hay21 {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 21
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let [serial, button, counter] = parts(code);
        tell(Fact::Serial(serial.into()));
        let action = match button {
            0x5A => Some(Action::OnOff),
            0xC3 => Some(Action::Mode),
            0x88 => Some(Action::Hold),
            _ => None,
        };
        tell(Fact::Button(button, action));
        tell(Fact::Counter(counter.into()));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let [serial, button, counter] = parts(code);
        Some(Remote { serial: serial.into(), button, counter: Some(counter.into()) })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let counter = u64::from(remote.counter.unwrap_or(0) & 0xF);
        Ok(code.with_key(u64::from(remote.button) << 13 | (remote.serial & 0xFF) << 5 | counter << 1 | 1))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        match (button, key) {
            (0x5A, Key::Up) | (0x88, Key::Down) => Some(0xC3),
            (0xC3 | 0x88, Key::Up) => Some(0x5A),
            (0x5A | 0xC3, Key::Down) => Some(0x88),
            _ => None,
        }
    }

    /// A step back is one forward by the same number of its lowest four bits, as upstream has it.
    fn count(counter: u32, press: &Press) -> u32 {
        let next = match press.step {
            Step::By(step) => counter + (step as u32 & 0xF),
            Step::AroundZero if matches!(counter, 1..0xE) => 0xE,
            Step::AroundZero => counter + 1,
        };
        if next > 0xF { 0 } else { next }
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}

/// The serial, the button and the counter.
fn parts(code: &Code) -> [u8; 3] {
    let key = code.key();
    [(key >> 5) as u8, (key >> 13) as u8, (key >> 1) as u8 & 0xF]
}
