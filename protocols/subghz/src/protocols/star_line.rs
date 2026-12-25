// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Bits, Kind, Listener, keeloq};
use crate::keeloq::{decrypt, encrypt, key_of_remote};
use crate::owner::Lock;
use crate::sender::Find;
use crate::{Code, Extra, Fact, Learning, Maker, MakerKey, Name, Owner, Protocol, Refused, Remote, Secret};

/// The remotes of the car alarms of Star Line and Cenmax. They have the cipher of KeeLoq, with other parts and pulses.
#[derive(Debug)]
pub(crate) struct StarLine;

const BITS: u8 = 64;
const HEADER: u32 = 1000;
const HEADER_TOLERANCE: u32 = 240;
/// The least pulses of the header that have to come before a code.
const LEAST_HEADER: u8 = 5;
const SHORT: Span = Span::new(250, 120);
const LONG: Span = Span::new(500, 120);
const PAIRS: Pairs =
    Pairs { first: Level::High, zero: [SHORT, SHORT], one: [LONG, LONG], end: End::First(620), kept: BITS };

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    /// How many pulses of the header came. It stays when a reset comes between them.
    header: u8,
    /// What was found last, as in KeeLoq.
    last: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// After a high pulse of the header.
    Header,
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_header = pulse.is_near(HEADER, HEADER_TOLERANCE);
        match &mut self.step {
            Step::Waiting if pulse.level() == Level::Low => self.header = 0,
            Step::Waiting if is_header => {
                self.header = self.header.saturating_add(1);
                self.step = Step::Header;
            }
            // Nothing stands between the header and the first bit.
            Step::Waiting if self.header >= LEAST_HEADER => self.step = Step::Reading(Reading::after(pulse)),
            Step::Waiting => {}
            Step::Header => {
                self.step = Step::Waiting;
                if !is_header {
                    self.header = 0;
                }
            }
            Step::Reading(reading) => match PAIRS.hear(reading, pulse) {
                Heard::More => {}
                Heard::Wrong => self.step = Step::Waiting,
                Heard::End(bits) => {
                    (self.step, self.header) = (Step::Waiting, 0);
                    return keeloq::unless_again(Protocol::StarLine, bits, &mut self.last);
                }
            },
        }
        None
    }

    fn reset(&mut self) {
        self.step = Step::Waiting;
    }
}

/// The two halves of a code: eight bits of the button and 24 of the serial, and what is encrypted.
fn halves(code: &Code) -> (u32, u32) {
    let key = code.reversed();
    ((key >> 32) as u32, key as u32)
}

/// What is encrypted, without the counter.
const fn check(fixed: u32) -> u32 {
    fixed & 0xFF00_0000 | (fixed & 0xFF) << 16
}

/// None when this key is not the one of the remote.
fn counter(code: &Code, lock: &Lock) -> Option<u32> {
    let Lock::Key(learning, key) = *lock else { return None };
    let (fixed, hopping) = halves(code);
    let plain = decrypt(hopping, key_of_remote(learning, key, fixed, 0)?);
    (plain & 0xFFFF_0000 == check(fixed)).then_some(plain & 0xFFFF)
}

impl Kind for StarLine {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let (fixed, hopping) = halves(code);
        if let Some(remote) = Self::remote(code, secret) {
            tell(Fact::Serial(remote.serial));
            tell(Fact::Button(remote.button, None));
            remote.counter.map(Fact::Counter).into_iter().for_each(&mut *tell);
        }
        tell(Fact::Fixed(fixed));
        tell(Fact::Hopping(hopping));
        tell(Fact::Maker(keeloq::maker(code, secret)));
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let (fixed, _) = halves(code);
        let counter = match secret {
            Secret::Maker(owner) => counter(code, owner.lock()),
            _ => None,
        };
        Some(Remote { serial: (fixed & 0xFF_FFFF).into(), button: (fixed >> 24) as u8, counter })
    }

    fn make(code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let Secret::Maker(owner) = secret else { return Err(Refused::NoMaker) };
        let Lock::Key(learning, key) = *owner.lock() else { return Err(Refused::NoMaker) };
        let fixed = u32::from(remote.button) << 24 | remote.serial as u32 & 0xFF_FFFF;
        let plain = check(fixed) | remote.counter.unwrap_or(0) & 0xFFFF;
        let hopping = encrypt(plain, key_of_remote(learning, key, fixed, 0).ok_or(Refused::NoMaker)?);
        let key = u64::from(fixed) << 32 | u64::from(hopping);
        Ok(code.with_key(bits::reversed(key, BITS.into())))
    }

    fn blank(bits: u16) -> Option<Code> {
        let blank = Code::heard(Protocol::StarLine, bits, 0).with(Extra::Maker(Maker::default()));
        Self::fits(bits).then_some(blank)
    }

    fn owner(code: &Code, key: &MakerKey) -> Option<Owner> {
        const LEARNINGS: [Learning; 2] = [Learning::Simple, Learning::Normal];
        let mut locks = LEARNINGS
            .into_iter()
            .filter(|learning| [*learning, Learning::Unknown].contains(&key.learning))
            // Some keys were written down with their bytes the other way round.
            .flat_map(|learning| [Lock::Key(learning, key.key), Lock::Key(learning, key.key.swap_bytes())])
            .step_by(if key.learning == Learning::Unknown { 1 } else { 2 });
        locks.find(|lock| counter(code, lock).is_some()).map(|lock| Owner::new(key.name, lock))
    }

    fn owned(code: &Code, owner: Option<&Owner>) -> Code {
        let name = owner.map(|owner| *owner.name()).or(code.maker().name).or(Some(Name::UNKNOWN));
        code.with(Extra::Maker(Maker { name, seed: None }))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.times(6, &[Pulse::high(HEADER), Pulse::low(HEADER)]).or_else(|| PAIRS.send(&mut find, *key, BITS))
    }
}
