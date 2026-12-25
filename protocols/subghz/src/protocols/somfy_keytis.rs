// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use super::somfy_telis::{self, BITS as FIRST_BITS, Burst, is_right, numbers, open, with_numbers};
use super::{Kind, Listener};
use crate::{Action, Code, Extra, Fact, Protocol, Refused, Remote, Secret};

/// Somfy's remotes for gates: what a [`SomfyTelis`](super::somfy_telis::SomfyTelis) says, and then for how long the
/// button is held.
#[derive(Debug)]
pub(crate) struct SomfyKeytis;

const HELD_BITS: u8 = 24;
const BITS: u8 = FIRST_BITS + HELD_BITS;
/// The first code after a press, with the checksum that it has of its own.
const JUST_PRESSED: u64 = 0xC4_0019;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears(somfy_telis::Ears);

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let bits = self.0.listen(pulse)?;
        let key = bits.before() << (64 - HELD_BITS) | bits.number() >> HELD_BITS;
        let held = bits.number() as u32 & 0xFF_FFFF;
        let is_code = bits.count() == BITS && is_right(key);
        is_code.then(|| Code::heard(Protocol::SomfyKeytis, BITS.into(), key).with(Extra::Held(held)))
    }
}

impl Kind for SomfyKeytis {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(Remote { serial, button, counter }) = Self::remote(code, secret) else { return };
        let action = match button {
            0x3 => Some(Action::Program),
            0x4 => Some(Action::Key(1)),
            _ => None,
        };
        tell(Fact::Serial(serial));
        tell(Fact::Button(button, action));
        counter.map(Fact::Counter).into_iter().for_each(&mut *tell);
        if let Extra::Held(held) = code.extra() {
            tell(Fact::Held(held >> 4 & 0xFF));
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let plain = open(code.key());
        Some(numbers(plain, (plain >> 48 & 0xF) as u8))
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let first = open(code.key()) >> 40 & 0xF0F0;
        Ok(code.with_key(with_numbers(first | u64::from(remote.button) << 8, remote)))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        const BURST: Burst = Burst { syncs: [12, 6], tail: (JUST_PRESSED, HELD_BITS as u32), silences: [1920, 30_415] };
        BURST.pulse(*key, at)
    }
}
