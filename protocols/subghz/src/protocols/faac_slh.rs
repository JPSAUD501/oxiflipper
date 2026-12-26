// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Kind, Listener};
use crate::keeloq::{decrypt, encrypt, key_of_remote};
use crate::owner::Lock;
use crate::remote::{around, next_up_to};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Key, Learning, MakerKey, Owner, Press, Protocol, Refused, Remote, Secret, Step};

/// The SLH remotes of FAAC and Genius, with the cipher of KeeLoq and a counter of 20 bits.
///
/// All remotes of one installation have the same seed, and nobody can read or make a code without it. A master remote
/// says it when it teaches a receiver or another remote.
#[derive(Debug)]
pub(crate) struct FaacSlh;

const BITS: u8 = 64;
const HEADER: u32 = 1190;
const HEADER_TOLERANCE: u32 = 300;
const SHORT: Span = Span::new(255, 100);
const LONG: Span = Span::new(595, 100);
const PAIRS: Pairs =
    Pairs { first: Level::High, zero: [SHORT, LONG], one: [LONG, SHORT], end: End::First(865), kept: u8::MAX };

const LAST_COUNTER: u32 = 0xF_FFFF;
/// What the code of a master remote starts with.
const MASTER: u64 = 0x520F;
/// Asks for the code of a master remote. The buttons of a remote have four bits, so it is none of them.
const TEACHING: u8 = 0x10;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) enum Ears {
    #[default]
    Waiting,
    Header,
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_header = pulse.is_near(HEADER, HEADER_TOLERANCE);
        match self {
            Self::Waiting if is_header && pulse.level() == Level::High => *self = Self::Header,
            Self::Waiting => {}
            Self::Header if is_header => *self = Self::Reading(Reading::default()),
            Self::Header => *self = Self::Waiting,
            Self::Reading(reading) => match PAIRS.hear(reading, pulse) {
                Heard::More => {}
                Heard::Wrong => *self = Self::Waiting,
                Heard::End(bits) if bits.count() == BITS => {
                    *self = Self::Waiting;
                    let code = Code::heard(Protocol::FaacSlh, BITS.into(), bits.number());
                    return Some(code.with(Extra::Seed(None)));
                }
                // What ends a code is the header of the next one.
                Heard::End(_) => *self = Self::Header,
            },
        }
        None
    }
}

/// What a master remote says.
fn teach(seed: u32, counter: u32) -> u64 {
    let low = counter & 0xFF;
    let mixed = (seed ^ (low * 0x0101_0101)).rotate_left(low & 0xF);
    MASTER << 48 | u64::from(mixed) << 16 | u64::from(low) << 8
}

/// The seed and the last eight bits of the counter, when it was a master remote that said it.
fn taught(key: u64) -> Option<(u32, u32)> {
    let low = (key >> 8) as u32 & 0xFF;
    let seed = ((key >> 16) as u32).rotate_right(low & 0xF) ^ (low * 0x0101_0101);
    (key >> 48 == MASTER && key & 0xFF == 0).then_some((seed, low))
}

/// What is encrypted with the counter: three digits of the fixed part, and others for every second code.
fn digits(fixed: u32, counter: u32) -> u32 {
    let (two, one) = if counter.is_multiple_of(2) { (fixed, fixed >> 8) } else { (fixed >> 16, fixed >> 12) };
    (two & 0xFF) << 24 | (one & 0xF) << 20
}

/// None when the seed or the key is not the one of this remote.
fn counter(key: u64, maker: u64, seed: u32) -> Option<u32> {
    let fixed = (key >> 32) as u32;
    let plain = decrypt(key as u32, key_of_remote(Learning::Faac, maker, fixed, seed)?);
    let counter = plain & LAST_COUNTER;
    (plain & !LAST_COUNTER == digits(fixed, counter)).then_some(counter)
}

/// The code of a master remote says it, whatever its file says.
fn seed(code: &Code) -> Option<u32> {
    match (taught(code.key()), *code.extra()) {
        (Some((seed, _)), _) => Some(seed),
        (None, Extra::Seed(seed)) => seed,
        _ => None,
    }
}

fn maker(secret: &Secret) -> Option<u64> {
    match secret {
        Secret::Maker(owner) => match *owner.lock() {
            Lock::Key(Learning::Faac, key) => Some(key),
            _ => None,
        },
        _ => None,
    }
}

impl Kind for FaacSlh {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Some((seed, counter)) = taught(code.key()) {
            tell(Fact::Programming);
            tell(Fact::Seed(Some(seed)));
            tell(Fact::Counter(counter));
        } else if let Some(remote) = Self::remote(code, secret) {
            tell(Fact::Serial(remote.serial));
            tell(Fact::Button(remote.button, None));
            remote.counter.map(Fact::Counter).into_iter().for_each(&mut *tell);
            tell(Fact::Seed(seed(code)));
            tell(Fact::Fixed((code.key() >> 32) as u32));
            tell(Fact::Hopping(code.key() as u32));
        }
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let key = code.key();
        if let Some((_, counter)) = taught(key) {
            // It does not say which remote it is.
            return Some(Remote { serial: 0, button: TEACHING, counter: Some(counter) });
        }
        let counter = maker(secret).zip(seed(code)).and_then(|(maker, seed)| counter(key, maker, seed));
        Some(Remote { serial: key >> 36, button: (key >> 32) as u8 & 0xF, counter })
    }

    fn make(code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let seed = seed(code).ok_or(Refused::NoSeed)?;
        if remote.button == TEACHING {
            // Only the key of the maker says how far another remote is, and a receiver would learn a wrong number.
            return remote.counter.map(|counter| code.with_key(teach(seed, counter))).ok_or(Refused::NoMaker);
        }
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let maker = maker(secret).ok_or(Refused::NoMaker)?;
        let counter = remote.counter.unwrap_or(0) & LAST_COUNTER;
        let fixed = (remote.serial as u32) << 4 | u32::from(remote.button);
        let key = key_of_remote(Learning::Faac, maker, fixed, seed).ok_or(Refused::NoMaker)?;
        let hopping = encrypt(digits(fixed, counter) | counter, key);
        Ok(code.with_key(u64::from(fixed) << 32 | u64::from(hopping)))
    }

    /// Up is what the master remote does, and nobody knows of another button.
    fn button(_button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        (key == Key::Up).then_some(TEACHING)
    }

    fn count(counter: u32, press: &Press) -> u32 {
        match (press.step, press.key) {
            // What a receiver learns is how far the remote is.
            (Step::AroundZero, Key::Up) => next_up_to(LAST_COUNTER, counter, Step::By(1)),
            (Step::AroundZero, _) => around(counter, [0, LAST_COUNTER]),
            (step, _) => next_up_to(LAST_COUNTER, counter, step),
        }
    }

    /// OK says the code of a master remote again.
    fn keeps_counter(button: u8, key: Key, _secret: &Secret) -> bool {
        button == TEACHING && key == Key::Ok
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then(|| Code::heard(Protocol::FaacSlh, bits, 0).with(Extra::Seed(None)))
    }

    /// Without the seed, any key of FAAC may be the one.
    fn owner(code: &Code, key: &MakerKey) -> Option<Owner> {
        let fits = seed(code).is_none_or(|seed| counter(code.key(), key.key, seed).is_some());
        (key.learning == Learning::Faac && fits).then(|| Owner::new(key.name, Lock::Key(key.learning, key.key)))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.pulses(&[Pulse::high(HEADER), Pulse::low(HEADER)]).or_else(|| PAIRS.send(&mut find, *key, BITS))
    }
}
