// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Preamble, Sent, Shape, Window};
use crate::sender::Find;
use crate::{Code, Fact, Protocol, Refused, Secret};

/// A gate remote. The last byte looks like a check, and upstream has no way to make it.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct NeroRadio;

const SHORT: u32 = 200;
const LONG: u32 = 400;
const TOLERANCE: u32 = 80;
const SENT: Sent = Sent {
    head: &[Pulse::high(830), Pulse::low(SHORT)],
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(SHORT * 23)),
    ..Sent::ONCE
};
/// Some remotes send one bit more, and then the silence is shorter.
const SENT_LONGER: Sent = Sent { last: Some(Pulse::low(1300)), ..SENT };

impl Paired for NeroRadio {
    const PROTOCOL: Protocol = Protocol::NeroRadio;
    const SHAPE: &'static Shape = &Shape {
        preamble: Some(Preamble { pulse: Window::near(SHORT, TOLERANCE), least: 82 }),
        level: Level::High,
        head: &[Window::near(SHORT * 4, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(Window::from(1250)),
    };
}

impl Kind for NeroRadio {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        matches!(bits, 56 | 57)
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Serial((key >> 28) << 16 | key >> 8 & 0xFFFF));
        tell(Fact::Checksum(key as u8, None));
        tell(Fact::Button((key >> 24) as u8 & 0xF, None));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let sent = if code.bits() == 57 { &SENT_LONGER } else { &SENT };
        let mut find = Find(at);
        find.times(49, &[Pulse::high(SHORT), Pulse::low(SHORT)])
            .or_else(|| sent.find(code.key(), code.bits().into(), &mut find))
    }
}
