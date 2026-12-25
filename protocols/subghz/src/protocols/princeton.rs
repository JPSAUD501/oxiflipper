// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{EarsForTwo, End, Paired, Repeated, Shape, Window};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Key, Pace, Protocol, Refused, Remote, Secret};

/// The chips PT2262 and EV1527, which are in most cheap remotes: 24 bits that never change.
///
/// Each bit is a long and a short pulse. Which one is high says which bit it is, and one is three times the other.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Princeton;

const BITS: u8 = 24;
/// In microseconds. The chips go at very different speeds, so much is allowed.
const SHORT: u32 = 390;
const LONG: u32 = 1170;
const TOLERANCE: u32 = 300;
/// The silence between two codes, in short pulses, when the one that was heard cannot be it.
pub(crate) const GUARD: u8 = 30;
/// How fast a new remote is that upstream makes, in microseconds.
const NEW: Pace = Pace { pulse: 400, guard: Some(GUARD) };

impl Paired for Princeton {
    const PROTOCOL: Protocol = Protocol::Princeton;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 36, TOLERANCE * 36)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(LONG, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::Stop(Window::from(LONG * 2)),
    };
}

impl Repeated for Princeton {
    fn timed(code: Code, length: u32, silence: u32) -> Code {
        let pulse = length / (u32::from(BITS) * 4 + 1);
        code.with(Extra::Pace(Pace { pulse, guard: Some(guard(silence, pulse)) }))
    }
}

/// How many short pulses the silence lasts, if that can be: 15 to 72.
fn guard(silence: u32, pace: u32) -> u8 {
    let guard = (silence + pace / 2).checked_div(pace);
    guard.and_then(checked_guard).unwrap_or(GUARD)
}

pub(crate) fn checked_guard(guard: u32) -> Option<u8> {
    u8::try_from(guard).ok().filter(|guard| (15..=72).contains(guard))
}

impl Kind for Princeton {
    type Listener = EarsForTwo<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Some(remote) = Self::remote(code, secret) {
            tell(Fact::Serial(remote.serial));
            tell(Fact::Button(remote.button, None));
        }
        if let Extra::Pace(pace) = code.extra() {
            tell(Fact::Pulse(pace.pulse));
            tell(Fact::Guard(silence(pace)));
        }
    }

    /// Some remotes have four bits for the button and some have eight, of which two pairs are the same.
    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let number = code.key() & 0xFF_FFFF;
        let (serial, button) = match number as u8 {
            button @ (0x30 | 0xC0) => (number >> 8, button),
            // So that it cannot be taken for one of four bits.
            button @ (0x03 | 0x0C) => (number >> 8, button | 0xF0),
            button => (number >> 4, button & 0xF),
        };
        Some(Remote { serial, button, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let button = u64::from(remote.button);
        let number = match remote.button {
            0x30 | 0xC0 => remote.serial << 8 | button,
            0xF3 | 0xFC => remote.serial << 8 | button & 0xF,
            _ => remote.serial << 4 | button & 0xF,
        };
        Ok(code.with_key(code.key() & !0xFF_FFFF | number & 0xFF_FFFF))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        let [up, down, left, right] = match button {
            0x1 => [0x2, 0x4, 0x8, 0xF],
            0x2 => [0x1, 0x4, 0x8, 0xF],
            0x4 => [0x2, 0x1, 0x8, 0xF],
            0x8 => [0x2, 0x1, 0x4, 0xF],
            0xF => [0x2, 0x1, 0x4, 0x8],
            0x30 => [0xC0, 0xF3, 0xFC, 0],
            0xC0 => [0x30, 0xF3, 0xFC, 0],
            0xF3 => [0xC0, 0x30, 0xFC, 0],
            0xFC => [0xC0, 0xF3, 0x30, 0],
            _ => return None,
        };
        let button = match key {
            Key::Ok => button,
            Key::Up => up,
            Key::Down => down,
            Key::Left => left,
            Key::Right => right,
        };
        (button != 0).then_some(button)
    }

    fn blank(bits: u16) -> Option<Code> {
        Some(Code::new(Protocol::Princeton, bits, 0)?.with(Extra::Pace(NEW)))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let Extra::Pace(pace) = code.extra() else { return None };
        let (short, long) = (pace.pulse, pace.pulse.saturating_mul(3));
        let mut find = Find(at);
        find.pairs(
            code.key(),
            BITS.into(),
            [Pulse::high(short), Pulse::low(long)],
            [Pulse::high(long), Pulse::low(short)],
        )
        .or_else(|| find.pulses(&[Pulse::high(short), Pulse::low(short.saturating_mul(silence(pace).into()))]))
    }
}

fn silence(pace: &Pace) -> u8 {
    pace.guard.and_then(|guard| checked_guard(guard.into())).unwrap_or(GUARD)
}
