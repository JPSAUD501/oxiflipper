// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse, Width};

use super::{Bits, Kind, Listener};
use crate::remote::{around, next};
use crate::sender::Find;
use crate::{Code, Fact, Key, Press, Protocol, Refused, Remote, Secret, Step};

/// A rolling code that hides its counter, and needs no secret to be read.
///
/// While a button is held, the remote sends the same counter with a number that says how long it has been held. That
/// number is also what the rest is mixed with.
#[derive(Debug)]
pub(crate) struct CameAtomo;

/// The first two start the code: a level that is high for one bit and a half.
const BITS: u16 = 62;
const HALF: u32 = 600;
const WHOLE: u32 = 1200;
const TOLERANCE: u32 = 250;

/// How long the button has been held, in the codes that upstream sends one after the other. A receiver wants to see
/// this number grow and start again.
const HELD: [u8; 8] = [10, 30, 125, 126, 127, 0, 1, 3];
const HELD_OF_NEW: u8 = 126;
const HEADER: [Pulse; 2] = [Pulse::high(WHOLE * 15), Pulse::low(WHOLE * 60)];
const START: [Pulse; 2] = [Pulse::high(WHOLE), Pulse::low(HALF)];
const SILENCE: u32 = 68_000;
/// The start, two halves for each bit, and the silence.
const PULSES: u32 = 2 + 60 * 2 + 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ears {
    is_reading: bool,
    halves: Manchester,
    /// Without the first one of the code, which is always 0 and nobody can hear.
    bits: Bits,
}

impl Default for Ears {
    fn default() -> Self {
        Self { is_reading: false, halves: Manchester::INSIDE_BIT, bits: Bits::EMPTY }
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_low = pulse.level() == Level::Low;
        if !self.is_reading {
            // The silence before a code is the long one in TOP42R and TOP44R, and the short one in TOP44RBN.
            let is_header = pulse.is_near(WHOLE * 10, TOLERANCE * 20) || pulse.is_near(WHOLE * 60, TOLERANCE * 40);
            self.is_reading = is_low && is_header;
            return None;
        }
        let width = if pulse.is_near(HALF, TOLERANCE) {
            Width::Half
        } else if pulse.is_near(WHOLE, TOLERANCE) {
            Width::Whole
        } else {
            let is_end = is_low && pulse.length() >= WHOLE * 2 + TOLERANCE;
            let code = (is_end && self.bits.count() == BITS as u8 - 1).then_some(self.bits.number());
            *self = Self { is_reading: is_end && code.is_none(), ..Self::default() };
            return code.map(|key| Code::heard(Protocol::CameAtomo, BITS, key));
        };
        match self.halves.feed(pulse.level(), width) {
            Ok(Some(first)) => self.bits.push(first == Level::High),
            Ok(None) => {}
            Err(_) => self.bits = Bits::SPOILED,
        }
        None
    }
}

/// What a code says: how long the button has been held, the counter, the serial and the button.
type Parts = [u8; 8];

/// Hides all but the last five bits, or shows them again.
fn mix(parts: &mut Parts) {
    let mut state = parts[0].wrapping_neg() & 0x7F;
    for at in 8..59 {
        state = state << 1 | u8::from(matches!(state >> 3 & 3, 1 | 2));
        if state & 0x80 != 0 {
            parts[at / 8] ^= 0x80 >> (at % 8);
        }
    }
}

fn open(key: u64) -> Parts {
    let mut parts = (!key << 4).to_be_bytes();
    parts[0] = (parts[0] ^ 5) & 0x7F;
    mix(&mut parts);
    parts
}

fn close(mut parts: Parts) -> u64 {
    mix(&mut parts);
    parts[0] = (parts[0] ^ 5) & 0x7F;
    !u64::from_be_bytes(parts) >> 4
}

/// A button that no remote was seen with stays apart from the real ones, which are 1 to 4.
const OTHER: u8 = 0x10;

impl Kind for CameAtomo {
    type Listener = Ears;
    type Frame = Parts;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let remote = read(code);
        tell(Fact::Serial(remote.serial));
        tell(Fact::Button(remote.button, None));
        remote.counter.map(Fact::Counter).into_iter().for_each(&mut *tell);
        tell(Fact::Held(open(code.key())[0].into()));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(read(code))
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let button = match remote.button {
            button @ 1..=4 => (button - 1) * 2,
            button if button & !0xF == OTHER => button & 0xF,
            _ => return Err(Refused::NoSuchButton),
        };
        let [c1, c0] = (remote.counter.unwrap_or(0) as u16).to_be_bytes();
        let [s3, s2, s1, s0] = (remote.serial as u32).to_be_bytes();
        let held = open(code.key())[0];
        Ok(code.with_key(close([held, c1, c0, s3, s2, s1, s0, button << 4])))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        Some(match (key, button) {
            (Key::Up, 1) => 2,
            (Key::Up, 2..=4) => 1,
            (Key::Down, 1 | 2) => 3,
            (Key::Down, 3 | 4) => 2,
            (Key::Left, 1..=3) => 4,
            (Key::Left, 4) => 3,
            _ => return None,
        })
    }

    fn count(counter: u32, press: &Press) -> u32 {
        match press.mode {
            0 => next(counter, press.step),
            1 => next(counter, Step::AroundZero),
            2 => around(counter, [0x807B, 0x807C, 0x007B, 0x007C]),
            _ => counter,
        }
    }

    fn after(code: &Code) -> Code {
        let mut parts = open(code.key());
        parts[0] = parts[0].wrapping_add(1);
        code.with_key(close(parts))
    }

    fn blank(bits: u16) -> Option<Code> {
        let key = close([HELD_OF_NEW, 0, 0, 0, 0, 0, 0, 0]);
        Self::fits(bits).then(|| Code::heard(Protocol::CameAtomo, bits, key))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Parts, Refused> {
        Ok(open(code.key()))
    }

    fn pulse(parts: &Parts, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        if let Some(pulse) = find.pulses(&HEADER) {
            return Some(pulse);
        }
        let mut parts = *parts;
        parts[0] = *HELD.get((find.0 / PULSES) as usize)?;
        let key = close(parts);
        // The last half joins the silence when it is low, and upstream does not make the silence longer for it.
        let silence = if key & 1 == 1 { SILENCE - HALF } else { SILENCE };
        let mut find = Find(find.0 % PULSES);
        find.pulses(&START)
            .or_else(|| find.halves(key, 60, HALF, Level::High))
            .or_else(|| find.pulses(&[Pulse::low(silence)]))
    }
}

fn read(code: &Code) -> Remote {
    let [_, c1, c0, s3, s2, s1, s0, button] = open(code.key());
    let button = match button >> 4 {
        button @ (0 | 2 | 4 | 6) => button / 2 + 1,
        button => button | OTHER,
    };
    Remote {
        serial: u32::from_be_bytes([s3, s2, s1, s0]).into(),
        button,
        counter: Some(u16::from_be_bytes([c1, c0]).into()),
    }
}
