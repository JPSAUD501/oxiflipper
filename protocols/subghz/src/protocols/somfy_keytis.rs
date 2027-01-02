// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use super::somfy_telis::{self, BITS as FIRST_BITS, Burst, is_right, numbers, open, with_numbers};
use super::{Found, Kind, Listener, tell_remote};
use crate::{Action, Code, Extra, Fact, Refused, Remote, Secret};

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
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        let Some(bits) = self.0.listen(pulse) else { return };
        let key = bits.before() << (64 - HELD_BITS) | bits.number() >> HELD_BITS;
        let held = bits.number() as u32 & 0xFF_FFFF;
        if bits.count() == BITS && is_right(key) {
            found.code_with(BITS, key, Extra::Held(held));
        }
    }
}

impl Kind for SomfyKeytis {
    type Listener = Ears;

    fn facts(code: &Code, _secret: &Secret, remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        let Some(remote) = remote else { return };
        let action = match remote.button {
            0x3 => Some(Action::Program),
            0x4 => Some(Action::Key(1)),
            _ => None,
        };
        tell_remote(remote, action, tell);
        if let Extra::Held(held) = code.extra() {
            tell(Fact::Held(held >> 4 & 0xFF));
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let plain = open(code.key());
        Some(numbers(plain, (plain >> 48 & 0xF) as u8))
    }

    fn make(code: &mut Code, remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let first = open(code.key()) >> 40 & 0xF0F0;
        code.set_key(with_numbers(first | u64::from(remote.button) << 8, remote));
        Ok(())
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        const BURST: Burst = Burst { syncs: [12, 6], tail: (JUST_PRESSED, HELD_BITS as u32), silences: [1920, 30_415] };
        BURST.pulse(code.key(), at)
    }
}
