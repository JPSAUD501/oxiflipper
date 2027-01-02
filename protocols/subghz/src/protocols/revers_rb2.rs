// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse};

use super::rolling::{Halves, Lengths, Sent};
use super::{Found, Kind, Listener};
use crate::{Code, Fact, Refused, Remote, Secret};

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
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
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
            return;
        }
        let key = self.0.bits.number();
        let is_code = self.0.bits.count() >= BITS && key & 0x3FF == 0x200 && key >> 48 & 0xFF == 0xFF;
        if is_code {
            self.reset();
            found.code(BITS, key);
        }
    }
}

const fn serial(code: &Code) -> u64 {
    code.key() >> 10 & 0xFFFF_FFFF
}

impl Kind for ReversRb2 {
    type Listener = Ears;

    fn facts(code: &Code, _secret: &Secret, _remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::serial(serial(code)));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: serial(code), button: 0, counter: None })
    }

    fn make(code: &mut Code, remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        let others = code.key() & !(u64::from(u32::MAX) << 10);
        code.set_key(others | (remote.serial & u64::from(u32::MAX)) << 10);
        Ok(())
    }

    fn blank(code: &mut Code) -> Result<(), Refused> {
        code.set_key(0xFFFF_F000_0000_0200);
        Ok(())
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        if at / SENT.pulses() < TIMES { SENT.pulse(code.key(), at % SENT.pulses()) } else { None }
    }
}
