// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse};

use super::rolling::{Halves, Lengths, LongBits, other_button};
use super::{Kind, Listener};
use crate::sender::Find;
use crate::{Action, Code, Fact, Key, Protocol, Refused, Remote, Secret};

/// Somfy's remotes for blinds, in the protocol that Somfy calls RTS.
///
/// Each byte of a code is mixed with the one before it, and that is all that hides it.
#[derive(Debug)]
pub(crate) struct SomfyTelis;

/// Without what a Keytis adds.
pub(super) const BITS: u8 = 56;
const HALF: u32 = 640;
const LENGTHS: Lengths = Lengths { half: HALF, tolerance: 250, end: 1530 };
const WAKE_UP: [Pulse; 2] = [Pulse::high(9415), Pulse::low(89_565)];
const SYNC: [Pulse; 2] = [Pulse::high(HALF * 4), Pulse::low(HALF * 4)];
const START: [Pulse; 2] = [Pulse::high(4550), Pulse::low(HALF)];
/// The least pairs of [`SYNC`] that have to come before a code.
const LEAST_SYNCS: u8 = 2;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    syncs: u8,
    /// After the high pulse of a pair.
    is_in_pair: bool,
    halves: Halves,
}

impl Ears {
    /// All that came between the start of a code and the silence after it.
    pub fn listen(&mut self, pulse: Pulse) -> Option<LongBits> {
        if self.halves.is_reading() {
            return self.halves.hear(pulse, &LENGTHS);
        }
        let is_sync = pulse.is_near(HALF * 4, 1000);
        if pulse.level() == Level::Low {
            // Noise between two pairs does not matter, as in upstream. Half a pair does.
            if self.is_in_pair && !is_sync {
                self.syncs = 0;
            }
            return None;
        }
        self.is_in_pair = is_sync;
        if is_sync {
            self.syncs = self.syncs.saturating_add(1);
        } else if self.syncs >= LEAST_SYNCS && pulse.is_near(HALF * 7, 1000) {
            *self = Self { halves: Halves::from(Manchester::INSIDE_BIT), ..Self::default() };
        }
        None
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let bits = self.listen(pulse)?;
        let is_code = bits.count() == BITS && is_right(bits.number());
        is_code.then(|| Code::heard(Protocol::SomfyTelis, BITS.into(), bits.number()))
    }
}

/// The four bits that make all of them together zero.
fn checksum(plain: u64) -> u64 {
    let sum = plain ^ plain >> 32;
    let sum = sum ^ sum >> 16;
    let sum = sum ^ sum >> 8;
    (sum ^ sum >> 4) & 0xF
}

pub(super) fn is_right(key: u64) -> bool {
    checksum(open(key)) == 0
}

pub(super) fn open(key: u64) -> u64 {
    let key = key & ((1 << BITS) - 1);
    key ^ key >> 8
}

pub(super) fn close(plain: u64) -> u64 {
    let key = plain ^ plain >> 8;
    let key = key ^ key >> 16;
    key ^ key >> 32
}

/// The code with this counter and serial, and the two bytes before them, whose last four bits become the checksum.
pub(super) fn with_numbers(first: u64, remote: &Remote) -> u64 {
    let counter = u64::from(remote.counter.unwrap_or(0) & 0xFFFF);
    let plain = (first & 0xFFF0) << 40 | counter << 24 | remote.serial & 0xFF_FFFF;
    close(plain | checksum(plain) << 40)
}

/// The counter and the serial are at the same place in both protocols.
pub(super) fn numbers(plain: u64, button: u8) -> Remote {
    Remote { serial: plain & 0xFF_FFFF, button, counter: Some((plain >> 24) as u32 & 0xFFFF) }
}

/// How a remote says a code three times.
#[derive(Clone, Copy, Debug)]
pub(super) struct Burst {
    /// How many pairs of [`SYNC`] come before the first one, and before the others.
    pub syncs: [u32; 2],
    /// What comes after the code itself, and how many bits that is.
    pub tail: (u64, u32),
    /// The silence between two of them, and after the last.
    pub silences: [u32; 2],
}

impl Burst {
    pub fn pulse(&self, key: u64, at: u32) -> Option<Pulse> {
        let [first, next] = self.syncs;
        let [between, last] = self.silences;
        let mut find = Find(at);
        find.pulses(&WAKE_UP).or_else(|| {
            [(first, between), (next, between), (next, last)].into_iter().find_map(|(syncs, silence)| {
                find.times(syncs, &SYNC)
                    .or_else(|| find.pulses(&START))
                    .or_else(|| find.halves(key, BITS.into(), HALF, Level::Low))
                    .or_else(|| find.halves(self.tail.0, self.tail.1, HALF, Level::Low))
                    .or_else(|| find.pulses(&[Pulse::low(silence)]))
            })
        })
    }
}

fn button(plain: u64) -> u8 {
    (plain >> 44 & 0xF) as u8
}

impl Kind for SomfyTelis {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let plain = open(code.key());
        let Remote { serial, button, counter } = numbers(plain, button(plain));
        let action = match button {
            0x1 => Some(Action::My),
            0x2 => Some(Action::Up),
            0x3 => Some(Action::MyUp),
            0x4 => Some(Action::Down),
            0x5 => Some(Action::MyDown),
            0x6 => Some(Action::UpDown),
            0x8 => Some(Action::Program),
            0x9 => Some(Action::SunWind),
            0xA => Some(Action::Wind),
            _ => None,
        };
        tell(Fact::Serial(serial));
        tell(Fact::Button(button, action));
        counter.map(Fact::Counter).into_iter().for_each(tell);
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let plain = open(code.key());
        Some(numbers(plain, button(plain)))
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let first = open(code.key()) >> 48;
        Ok(code.with_key(with_numbers(first << 8 | u64::from(remote.button) << 4, remote)))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        other_button(button, key, &[0x1, 0x4, 0x8], 0x2)
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then(|| Code::heard(Protocol::SomfyTelis, bits, close(0xA7 << 48)))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        const BURST: Burst = Burst { syncs: [2, 7], tail: (0, 0), silences: [30_415; 2] };
        BURST.pulse(*key, at)
    }
}
