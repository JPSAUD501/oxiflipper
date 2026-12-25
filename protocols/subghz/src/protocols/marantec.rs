// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Crc, Level, Manchester, Pulse, Width};

use super::{Bits, Kind, Listener};
use crate::sender::Find;
use crate::{Code, Fact, Protocol, Refused, Remote, Secret};

/// The garage remotes of Marantec.
///
/// Each bit is a low half and a high one, or for a 0 the other way around. The first bit is always 1, so its low half
/// cannot be told from the silence before it.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Marantec;

const BITS: u8 = 49;
const HALF: u32 = 1000;
const WHOLE: u32 = 2000;
const TOLERANCE: u32 = 200;
const SILENCE: u32 = 10_000;
const CHECK: Crc = Crc { width: 8, polynomial: 0x1D, start: 1, is_reflected: false, flip: 0 };

/// What the last byte of a key should be.
fn check(key: u64) -> u8 {
    let [_, data @ .., _] = key.to_be_bytes();
    CHECK.of(&data) as u8
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ears {
    is_reading: bool,
    halves: Manchester,
    /// Without the first one.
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
        let width = if !self.is_reading {
            None
        } else if pulse.is_near(HALF, TOLERANCE) {
            Some(Width::Half)
        } else if pulse.is_near(WHOLE, TOLERANCE) {
            Some(Width::Whole)
        } else {
            None
        };
        let Some(width) = width else {
            let is_end = self.is_reading && is_low && pulse.length() >= WHOLE * 2 + TOLERANCE;
            let is_code = is_end && self.bits.count() == BITS - 1;
            let key = 1 << (BITS - 1) | self.bits.number();
            let is_start = is_end || is_low && pulse.is_near(SILENCE, TOLERANCE * 8);
            *self = Self { is_reading: is_start && !is_code, ..Self::default() };
            return is_code.then(|| Code::heard(Protocol::Marantec, BITS.into(), key));
        };
        match self.halves.feed(pulse.level(), width) {
            Ok(Some(first)) => self.bits.push(first == Level::Low),
            Ok(None) => {}
            Err(_) => self.bits = Bits::SPOILED,
        }
        None
    }
}

impl Kind for Marantec {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(remote) = Self::remote(code, secret) else { return };
        tell(Fact::Serial(remote.serial));
        tell(Fact::Checksum(code.key() as u8, Some(check(code.key()) == code.key() as u8)));
        tell(Fact::Button(remote.button, None));
    }

    /// The button is in the middle of the serial.
    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let key = code.key();
        let serial = key >> 12 & 0xFFFF_FF00 | key >> 8 & 0xFF;
        Some(Remote { serial, button: (key >> 16) as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let serial = (remote.serial & 0xFFFF_FF00) << 12 | (remote.serial & 0xFF) << 8;
        let key = code.key() & !(u64::MAX >> 20) | serial | u64::from(remote.button & 0xF) << 16;
        Ok(code.with_key(key | u64::from(check(key))))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Marantec, bits, 0x130 << 40)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let bits = u32::from(BITS);
        // The low half at the end is part of the silence after it.
        if at == bits * 2 - 1 && code.key() & 1 == 0 {
            return None;
        }
        match at {
            0 => Some(Pulse::low(SILENCE)),
            _ => Find(at).halves(code.key(), bits, HALF, Level::Low),
        }
    }
}
