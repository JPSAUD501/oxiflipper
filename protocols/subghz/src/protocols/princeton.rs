// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Bits, Kind, Listener};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Key, Pace, Protocol, Refused, Remote, Secret};

/// The chips PT2262 and EV1527, which are in most cheap remotes: 24 bits that never change.
///
/// Each bit is a long and a short pulse. Which one is high says which bit it is, and one is three times the other.
#[derive(Debug)]
pub(crate) struct Princeton;

const BITS: u8 = 24;
/// In microseconds. The chips go at very different speeds, so much is allowed.
const SHORT: u32 = 390;
const LONG: u32 = 1170;
const TOLERANCE: u32 = 300;
/// The silence between two codes, in short pulses, when the one that was heard cannot be it.
pub(crate) const GUARD: u8 = 30;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    bits: Bits,
    /// How long the code was until now. It says how fast the chip is.
    length: u32,
    /// The code before this one. One alone could be noise, so it has to come twice.
    last: u32,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    High,
    /// With the length of the high pulse before it.
    Low(u32),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        match (self.step, pulse.level()) {
            (Step::Waiting, Level::Low) if pulse.is_near(SHORT * 36, TOLERANCE * 36) => self.start(),
            (Step::Waiting, _) | (Step::High, Level::Low) => {}
            (Step::High, Level::High) => {
                self.length = self.length.saturating_add(pulse.length());
                self.step = Step::Low(pulse.length());
            }
            (Step::Low(_), Level::Low) if pulse.length() >= LONG * 2 => {
                let code = (self.bits.count() == BITS).then_some(self.bits.number() as u32);
                let pace = self.length / (u32::from(BITS) * 4 + 1);
                self.start();
                let last = code.map(|code| core::mem::replace(&mut self.last, code))?;
                if last == self.last && last != 0 {
                    self.step = Step::Waiting;
                    let pace = Pace { pulse: pace, guard: Some(guard(pulse.length(), pace)) };
                    return Some(Code::heard(Protocol::Princeton, BITS.into(), last.into()).with(Extra::Pace(pace)));
                }
            }
            (Step::Low(high), Level::Low) => {
                self.length = self.length.saturating_add(pulse.length());
                let is_short = |length: u32| length.abs_diff(SHORT) < TOLERANCE;
                let is_long = |length: u32| length.abs_diff(LONG) < TOLERANCE * 3;
                self.step = Step::High;
                if is_short(high) && is_long(pulse.length()) {
                    self.bits.push(false);
                } else if is_long(high) && is_short(pulse.length()) {
                    self.bits.push(true);
                } else {
                    self.step = Step::Waiting;
                }
            }
            (Step::Low(_), Level::High) => self.step = Step::Waiting,
        }
        None
    }
}

impl Ears {
    fn start(&mut self) {
        *self = Self { step: Step::High, last: self.last, ..Self::default() };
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
    type Listener = Ears;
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
