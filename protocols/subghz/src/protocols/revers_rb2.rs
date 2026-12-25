// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse};

use super::rolling::{Halves, Lengths, Sent};
use super::{Kind, Listener};
use crate::{Code, Fact, Protocol, Refused, Remote, Secret};

/// The remotes RB2 and RB2M of Revers, which have one button and always say the same.
#[derive(Debug)]
pub(crate) struct ReversRb2;

const BITS: u8 = 64;
const HALF: u32 = 250;
const TOLERANCE: u32 = 160;
/// The silence between two codes is so short that it can pass for a part of one, so nothing ends with it.
const LENGTHS: Lengths = Lengths { half: HALF, tolerance: TOLERANCE, end: u32::MAX };
const SENT: Sent = Sent { bits: BITS as u32, half: HALF, one: Level::Low, silence: 320 };
const TIMES: u32 = 6;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears(Halves);

impl Listener for Ears {
    /// Nothing says where a code starts, so it looks at the last 64 bits after each one.
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        self.0.hear(pulse, &LENGTHS);
        if self.0.is_spoiled() {
            self.reset();
        }
        if !self.0.is_reading() {
            // The silence and the first half of the first bit, which is always a 1.
            if pulse.level() == Level::Low && pulse.is_near(600, TOLERANCE) {
                self.0 = Halves::from(Manchester::INSIDE_BIT);
                self.0.bits.push(true);
            }
            return None;
        }
        let key = self.0.bits.number();
        let is_code = self.0.bits.count() >= BITS && key & 0x3FF == 0x200 && key >> 48 & 0xFF == 0xFF;
        is_code.then(|| {
            self.reset();
            Code::heard(Protocol::ReversRb2, BITS.into(), key)
        })
    }
}

const fn serial(code: &Code) -> u64 {
    code.key() >> 10 & 0xFFFF_FFFF
}

impl Kind for ReversRb2 {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Serial(serial(code)));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: serial(code), button: 0, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let others = code.key() & !(u64::from(u32::MAX) << 10);
        Ok(code.with_key(others | (remote.serial & u64::from(u32::MAX)) << 10))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::ReversRb2, bits, 0xFFFF_F000_0000_0200)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        if at / SENT.pulses() < TIMES { SENT.pulse(*key, at % SENT.pulses()) } else { None }
    }
}
