// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::{Action, Code, Fact, Protocol, Refused, Secret};

/// A chip whose remote has a serial, and four switches that the buttons turn on and off.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Holtek;

const BITS: u16 = 40;
const SHORT: u32 = 430;
const LONG: u32 = 870;
const TOLERANCE: u32 = 100;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 36), Pulse::high(SHORT)],
    zero: [Pulse::low(SHORT), Pulse::high(LONG)],
    one: [Pulse::low(LONG), Pulse::high(SHORT)],
    ..Sent::ONCE
};

/// The first four bits are always the same.
const fn has_start(key: u64) -> bool {
    key >> 36 & 0xF == 0x5
}

impl Paired for Holtek {
    const PROTOCOL: Protocol = Protocol::Holtek;
    const GOES_ON: bool = true;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 36, TOLERANCE * 36), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 2)],
        one: [Window::near(LONG, TOLERANCE * 2), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 10 + TOLERANCE)),
    };

    fn code(bits: Bits) -> Option<Code> {
        let is_whole = u16::from(bits.count()) == BITS && has_start(bits.number());
        is_whole.then(|| Code::heard(Protocol::Holtek, BITS, bits.number()))
    }
}

impl Kind for Holtek {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        const UNTOUCHED: u64 = 0xA;
        let key = code.key();
        if !has_start(key) {
            return;
        }
        tell(Fact::Serial(bits::reversed(key >> 16 & 0xF_FFFF, 20)));
        let state = |switch: &u8| key >> ((switch - 1) * 4) & 0xF;
        let Some(switch) = (1_u8..=4).find(|switch| state(switch) != UNTOUCHED) else { return };
        let action = match state(&switch) {
            0xE => Some(Action::On),
            0xB => Some(Action::Off),
            _ => None,
        };
        tell(Fact::Button(switch, action));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
