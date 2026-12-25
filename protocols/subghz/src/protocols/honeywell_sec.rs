// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Crc, Level, Manchester, Pulse, Width};

use super::{Bits, Kind, Listener};
use crate::{Channel, Code, Fact, Protocol, Refused, Secret, State};

/// The sensors of Honeywell alarms and of 2GIG, for doors and windows.
///
/// A 1 is a low half and a high one. Fifteen of them and a 0 come first, and not all of those are heard, so whoever
/// listens only asks for the last fourteen of these bits.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct HoneywellSec;

const BITS: u16 = 64;
const HALF: u32 = 143;
const WHOLE: u32 = 280;
const TOLERANCE: u32 = 51;
const SILENCE: u32 = WHOLE * 300;
const START: u64 = 0xFFFE << 48;
/// How many bits are sent. The first one of a key only fills it up.
const SENT: u32 = 63;

/// Whether the last 48 bits are what a sensor says, by the check at their end. Each brand has its own.
fn is_whole(key: u64) -> bool {
    let polynomial = match key >> 44 & 0xF {
        0x2 | 0x4 | 0xA => 0x8050,
        0x8 => 0x8005,
        _ => return false,
    };
    let [_, _, data @ .., _, _] = key.to_be_bytes();
    let check = Crc { width: 16, polynomial, start: 0, is_reflected: false, flip: 0 };
    check.of(&data) == key as u16
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ears {
    is_waiting: bool,
    halves: Manchester,
    bits: Bits,
}

impl Default for Ears {
    fn default() -> Self {
        Self { is_waiting: true, halves: Manchester::INSIDE_BIT, bits: Bits::EMPTY }
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let width = if pulse.is_near(HALF, TOLERANCE) {
            Width::Half
        } else if pulse.is_near(WHOLE, TOLERANCE * 2) {
            Width::Whole
        } else {
            self.reset();
            return None;
        };
        // The first bit is a 1, so what is low before anything else is the first half of it.
        if self.is_waiting && pulse.level() == Level::Low {
            return None;
        }
        self.is_waiting = false;
        match self.halves.feed(pulse.level(), width) {
            Ok(Some(first)) => self.bits.push(first == Level::Low),
            Ok(None) => return None,
            // It was the second half of one bit and the first half of the next, so now we know where the bits are.
            Err(_) => {
                *self = Self { is_waiting: false, ..Self::default() };
                return None;
            }
        }
        let key = self.bits.number();
        if key >> 48 & 0x3FFF != 0x3FFE || !is_whole(key) {
            return None;
        }
        self.reset();
        Some(Code::heard(Protocol::HoneywellSec, BITS, START | key & !(0xFFFF << 48)))
    }
}

impl Kind for HoneywellSec {
    type Listener = Ears;
    type Frame = Code;

    /// Files from before the start was filled up have fewer bits.
    fn fits(bits: u16) -> bool {
        matches!(bits, 62..=BITS)
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::PrintedSerial((key >> 24) as u32 & 0xF_FFFF));
        tell(Fact::Channel(Channel::Number((key >> 44) as u8 & 0xF)));
        let states = [
            (State::Open, 23),
            (State::Tampered, 22),
            (State::ReedOpen, 21),
            (State::Alarm, 20),
            (State::LowBattery, 19),
            (State::Heartbeat, 18),
        ];
        states.into_iter().for_each(|(state, bit)| tell(Fact::State(state, key >> bit & 1 == 1)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(code.with_key(START | code.key() & !(0xFFFF << 48)))
    }

    /// Two halves of the same level are a little shorter together than two alone, so the second one of a bit is.
    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let is_one = |place: u32| code.key() >> (SENT - 1 - place) & 1 == 1;
        let place = at / 2;
        if place < SENT {
            let is_high = is_one(place) == (at % 2 == 1);
            let is_joined = at % 2 == 1 && place + 1 < SENT && is_one(place) != is_one(place + 1);
            let level = if is_high { Level::High } else { Level::Low };
            return Some(Pulse::new(level, if is_joined { WHOLE - HALF } else { HALF }));
        }
        // The low half at the end is part of it.
        let last = if is_one(SENT - 1) { 0 } else { HALF };
        (at == SENT * 2).then(|| Pulse::low(SILENCE - last))
    }
}
