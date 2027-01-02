// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse};

use super::rolling::{Halves, Lengths, Sent};
use super::{Found, Kind, Listener};
use crate::{Code, Extra, Fact, Refused, Remote, Secret, Switches};

/// A remote whose ten switches say which one it is.
///
/// It says the same in fifteen codes, each hidden with another number, and the last four bits say with which.
#[derive(Debug)]
pub(crate) struct CameTwee;

const BITS: u8 = 54;
const HALF: u32 = 500;
const SILENCE: u32 = 51_000;
const LENGTHS: Lengths = Lengths { half: HALF, tolerance: 250, end: 2250 };
const SENT: Sent = Sent { bits: BITS as u32, half: HALF, one: Level::High, silence: SILENCE };
const CODES: u32 = 15;
/// What comes before the hidden part, in every remote.
const FIRST: u64 = 0x3F_FF72 << 32;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears(Halves);

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        if !self.0.is_reading() {
            if pulse.level() == Level::Low && pulse.is_near(SILENCE, 5000) {
                self.0 = Halves::from(Manchester::BETWEEN_BITS);
            }
            return;
        }
        let Some(bits) = self.0.hear(pulse, &LENGTHS) else { return };
        self.0 = Halves::from(Manchester::BETWEEN_BITS);
        // Here a 1 is high first.
        let key = !bits.number() & ((1 << BITS) - 1);
        if bits.count() == BITS {
            found.code(BITS, key);
        }
    }
}

const fn mask(which: u32) -> u32 {
    0x0E0E_0E00 + 0x0F0F_0F11 * which
}

fn key(plain: u32) -> u64 {
    // Files have the first of the codes, as in upstream.
    FIRST | u64::from(plain ^ mask(CODES - 1))
}

/// What all the codes of a remote have in common. None when none of them ends like this one.
fn open(code: &Code) -> Option<u32> {
    let hidden = code.key() as u32;
    let which = hidden & 0xF;
    (which < CODES).then(|| hidden ^ mask(which))
}

impl Kind for CameTwee {
    type Listener = Ears;

    fn facts(code: &Code, _secret: &Secret, _remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        if let Some(plain) = open(code) {
            tell(Fact::Button((plain >> 6 & 0xF) as u8, None));
            tell(Fact::Switches(Switches::two(10, (plain >> 18) as u16)));
        }
    }

    /// The serial is all that the remote says, with its button.
    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        open(code).map(|plain| Remote { serial: (plain >> 4 & 0xFF_FFFF).into(), button: 0, counter: None })
    }

    fn make(code: &mut Code, remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        code.set_key(key((remote.serial as u32 & 0xFF_FFFF) << 4));
        code.set_extra(Extra::None);
        Ok(())
    }

    fn blank(code: &mut Code) -> Result<(), Refused> {
        code.set_key(key(0));
        Ok(())
    }

    fn of_press(code: &mut Code) {
        if let Some(plain) = open(code) {
            code.set_key(plain.into());
        }
    }

    fn ready(code: &mut Code, _secret: &Secret) -> Result<(), Refused> {
        open(code).map(drop).ok_or(Refused::CannotBeSent)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let which = (CODES - 1).checked_sub(at / SENT.pulses())?;
        SENT.pulse(FIRST | u64::from(open(code)? ^ mask(which)), at % SENT.pulses())
    }
}
