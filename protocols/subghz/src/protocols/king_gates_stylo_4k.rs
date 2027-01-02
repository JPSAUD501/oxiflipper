// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Found, Kind, Listener, tell_remote};
use crate::keeloq::{decrypt, encrypt};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Learning, Lock, MakerKey, Owner, Refused, Remote, Secret};

/// The Stylo 4K remotes of King Gates. They have the cipher of KeeLoq, in a longer code.
///
/// The key of a code has the part that stays the same, and [`Extra::Rest`] has the one that is encrypted, before four
/// bits that are always 0.
#[derive(Debug)]
pub(crate) struct KingGatesStylo4k;

const FIXED: u8 = 53;
const REST: u8 = 36;
const BITS: u8 = FIXED + REST;
/// The first ones, which are out of the 64 bits that [`Bits`](super::Bits) keeps when the last one comes.
const EARLY: u8 = BITS - 64;

const SHORT: Span = Span::new(400, 140);
const LONG: Span = Span::new(1100, 280);
const PAIRS: Pairs =
    Pairs { first: Level::Low, zero: [LONG, SHORT], one: [SHORT, LONG], end: End::First(3300), kept: u8::MAX };

const HEADER: Pulse = Pulse::high(400);
/// The least pulses of the header that have to come before a code.
const LEAST_HEADER: u8 = 3;
const HEADER_END: Pulse = Pulse::low(2200);
const START: Pulse = Pulse::high(800);
const TOLERANCE: u32 = 140;

/// Stands beside the button in the part that is encrypted.
const MARK: u32 = 0xC;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    /// How many pulses of the header came. It stays when a reset comes between them.
    header: u8,
    early: u32,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// After a high pulse of the header.
    Header,
    Start,
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        let is_high = pulse.level() == Level::High;
        let is_header = pulse.is_near(HEADER.length(), TOLERANCE);
        match &mut self.step {
            Step::Waiting if is_high && is_header => {
                self.header = self.header.saturating_add(1);
                self.step = Step::Header;
            }
            Step::Header if is_header => self.step = Step::Waiting,
            Step::Header if self.header >= LEAST_HEADER && pulse.is_near(HEADER_END.length(), TOLERANCE * 2) => {
                self.step = Step::Start;
            }
            Step::Header => (self.step, self.header) = (Step::Waiting, 0),
            Step::Start if is_high && pulse.is_near(START.length(), TOLERANCE * 2) => {
                (self.step, self.header) = (Step::Reading(Reading::default()), 0);
            }
            Step::Waiting | Step::Start => {}
            Step::Reading(reading) => match PAIRS.hear(reading, pulse) {
                Heard::More if reading.bits.count() == EARLY => self.early = reading.bits.number() as u32,
                Heard::More => {}
                Heard::Wrong => self.step = Step::Waiting,
                Heard::End(bits) => {
                    self.step = Step::Waiting;
                    let key = u64::from(self.early) << (FIXED - EARLY) | bits.number() >> REST;
                    let rest = bits.number() & ((1 << REST) - 1);
                    if bits.count() == BITS {
                        found.code_with(BITS, key, Extra::Rest(rest));
                    }
                }
            },
        }
    }

    fn reset(&mut self) {
        self.step = Step::Waiting;
    }
}

/// The part that stays the same, read from its other end.
fn fixed(code: &Code) -> u64 {
    bits::reversed(code.key(), FIXED.into())
}

fn button(fixed: u64) -> u8 {
    (fixed >> 17) as u8 & 0xF
}

fn serial(fixed: u64) -> u32 {
    (fixed >> 5) as u32 & 0xFFFF_0000 | fixed as u32 & 0xFFFF
}

/// What is encrypted, without the counter.
fn check(serial: u32, button: u8) -> u32 {
    u32::from(button) << 28 | MARK << 24 | (serial & 0xFF) << 16
}

/// None when this key is not the one of the remote.
fn counter(code: &Code, key: u64) -> Option<u32> {
    let Extra::Rest(rest) = *code.extra() else { return None };
    let plain = decrypt(bits::reversed(rest >> 4, 32) as u32, key);
    let fixed = fixed(code);
    (plain & 0xFFFF_0000 == check(serial(fixed), button(fixed))).then_some(plain & 0xFFFF)
}

fn maker(secret: &Secret) -> Option<u64> {
    match secret {
        Secret::Maker(owner) => match *owner.lock() {
            Lock::Key(Learning::Simple, key) => Some(key),
            _ => None,
        },
        _ => None,
    }
}

impl Kind for KingGatesStylo4k {
    type Listener = Ears;

    fn facts(_code: &Code, _secret: &Secret, remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        if let Some(remote) = remote {
            tell_remote(remote, None, tell);
        }
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let fixed = fixed(code);
        let counter = maker(secret).and_then(|key| counter(code, key));
        Some(Remote { serial: serial(fixed).into(), button: button(fixed), counter })
    }

    fn make(code: &mut Code, remote: &Remote, secret: &Secret) -> Result<(), Refused> {
        let maker = maker(secret).ok_or(Refused::NoMaker)?;
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let (high, low) = (remote.serial >> 16 & 0xFFFF, remote.serial & 0xFFFF);
        let rest = fixed(code) & !(0xFFFF << 21 | 0xF << 17 | 0xFFFF);
        let fixed = rest | high << 21 | u64::from(remote.button) << 17 | low;
        let plain = check(remote.serial as u32, remote.button) | remote.counter.unwrap_or(0) & 0xFFFF;
        let hopping = bits::reversed(encrypt(plain, maker).into(), 32) << 4;
        code.set_key(bits::reversed(fixed, FIXED.into()));
        code.set_extra(Extra::Rest(hopping));
        Ok(())
    }

    fn owner(code: &Code, key: &MakerKey) -> Option<Owner> {
        let fits = key.learning == Learning::Simple && counter(code, key.key).is_some();
        fits.then(|| Owner::new(key.name, Lock::Key(key.learning, key.key)))
    }

    fn ready(code: &mut Code, _secret: &Secret) -> Result<(), Refused> {
        if matches!(code.extra(), Extra::Rest(_)) { Ok(()) } else { Err(Refused::CannotBeSent) }
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let Extra::Rest(rest) = code.extra() else { return None };
        let mut find = Find(at);
        find.pulses(&[Pulse::low(9500)])
            .or_else(|| find.times(11, &[HEADER, Pulse::low(HEADER.length())]))
            .or_else(|| find.pulses(&[HEADER, HEADER_END, START]))
            .or_else(|| PAIRS.send(&mut find, code.key(), FIXED))
            .or_else(|| PAIRS.send(&mut find, *rest, REST))
    }
}
