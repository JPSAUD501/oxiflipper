// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_signal::{Level, Pulse, bits};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Bits, Found, Kind, Listener, tell_remote};
use crate::count::{around, next};
use crate::keeloq::{decrypt, discriminator, encrypt, key_of_remote};
use crate::sender::Find;
use crate::{
    Code, Extra, Fact, Key, Learning, Lock, Maker, MakerKey, Name, Owner, Press, Refused, Remote, Secret, Step,
};

/// The chips HCS200 to HCS410 of Microchip, which are in the remotes of a hundred makers.
///
/// Half of the code is always the same and says which remote it is. The other half is encrypted, and has the counter.
#[derive(Debug)]
pub(crate) struct KeeLoq;

const BITS: u8 = 64;
const SHORT: Span = Span::new(400, 140);
const LONG: Span = Span::new(800, 280);
const PAIRS: Pairs =
    Pairs { first: Level::High, zero: [LONG, SHORT], one: [SHORT, LONG], end: End::Second(940), kept: BITS };

const HEADER: Pulse = Pulse::high(400);
const HEADER_TOLERANCE: u32 = 140;
const HEADER_END: Pulse = Pulse::low(4000);
/// The least short pulses that have to come before a code.
const LEAST_HEADER: u8 = 3;

const BFT: &str = "BFT";
/// The button that teaches a remote to a receiver, for the makers that have one.
const TEACHING: u8 = 0xF;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Listening,
    /// How many short pulses came. It stays when a reset comes between them.
    header: u8,
    /// What was found last.
    last: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Listening {
    #[default]
    Waiting,
    /// After a high pulse of the header.
    Header,
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        let is_header = pulse.is_near(HEADER.length(), HEADER_TOLERANCE);
        match &mut self.step {
            Listening::Waiting if is_header && pulse.level() == Level::High => {
                self.header = self.header.saturating_add(1);
                self.step = Listening::Header;
            }
            Listening::Waiting => {}
            Listening::Header if is_header => self.step = Listening::Waiting,
            Listening::Header
                if self.header >= LEAST_HEADER && pulse.is_near(HEADER_END.length(), HEADER_TOLERANCE * 10) =>
            {
                self.step = Listening::Reading(Reading::default());
            }
            Listening::Header => (self.step, self.header) = (Listening::Waiting, 0),
            Listening::Reading(reading) => match PAIRS.hear(reading, pulse) {
                Heard::More => {}
                Heard::Wrong => (self.step, self.header) = (Listening::Waiting, 0),
                Heard::End(bits) => {
                    self.step = Listening::Waiting;
                    if is_whole(bits) {
                        self.header = 0;
                    }
                    unless_again(bits, &mut self.last, found);
                }
            },
        }
    }

    fn reset(&mut self) {
        self.step = Listening::Waiting;
    }
}

/// Two more bits say that the battery is weak, and that this is a repeat. Some remotes leave them out.
fn is_whole(bits: Bits) -> bool {
    (BITS..=BITS + 2).contains(&bits.count())
}

/// The code with these bits. A remote says the same again for as long as it is held, and that is not a new code.
pub(super) fn unless_again(bits: Bits, last: &mut Bits, found: &mut Found) {
    if is_whole(bits) && mem::replace(last, bits).number() != bits.number() {
        found.code(BITS, bits.number());
    }
}

/// The two halves of a code.
#[derive(Clone, Copy, Debug)]
struct Halves {
    /// Four bits of the button and 28 of the serial.
    fixed: u32,
    hopping: u32,
}

impl Halves {
    fn of(code: &Code) -> Self {
        let key = code.reversed();
        Self { fixed: (key >> 32) as u32, hopping: key as u32 }
    }

    const fn button(self) -> u8 {
        (self.fixed >> 28) as u8
    }

    const fn serial(self) -> u32 {
        self.fixed & 0x0FFF_FFFF
    }

    /// The counter, when this lock is the one of the remote.
    fn counter(self, name: &Name, lock: &Lock, seed: u32) -> Option<u32> {
        let (learning, key) = match *lock {
            Lock::Open => return Some(self.hopping >> 16),
            Lock::Key(learning, key) => (learning, key),
        };
        let plain = decrypt(self.hopping, key_of_remote(learning, key, self.fixed, seed)?);
        let said = plain >> 16 & 0xFFF;
        let is_right = if name.as_str() == "Centurion" && learning == Learning::Normal {
            said & 0x3FF == discriminator(name, self.serial())
        } else {
            // Some chips only have the lowest eight bits of the serial there, and some have nothing.
            said & 0xFF == self.fixed & 0xFF || said & 0xFF == 0
        };
        (is_right && plain >> 28 == self.fixed >> 28).then_some(plain & 0xFFFF)
    }
}

/// The seed of a remote. BFT has some whose seed is their serial, and then nobody has to know it.
fn seed(maker: &Name, seed: Option<u32>, serial: u32) -> u32 {
    match seed {
        None | Some(0) if maker.as_str() == BFT => serial,
        seed => seed.unwrap_or(0),
    }
}

/// The makers that encrypt nothing.
fn is_open(name: &Name) -> bool {
    [Owner::AN_MOTORS, Owner::HCS101].iter().any(|owner| owner.name() == name)
}

fn name(secret: &Secret) -> &str {
    match secret {
        Secret::Maker(owner) => owner.name().as_str(),
        _ => "",
    }
}

/// Who made the remote, as far as its file or a key says.
pub(super) fn maker(code: &Code, secret: &Secret) -> Option<Name> {
    match secret {
        Secret::Maker(owner) => Some(*owner.name()),
        _ => code.maker().name.filter(|name| *name != Name::UNKNOWN),
    }
}

impl Kind for KeeLoq {
    type Listener = Ears;

    fn facts(code: &Code, secret: &Secret, remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        let halves = Halves::of(code);
        if let Some(remote) = remote {
            tell_remote(remote, None, tell);
        }
        tell(Fact::Fixed(halves.fixed));
        tell(Fact::Hopping(halves.hopping));
        let maker = maker(code, secret);
        tell(Fact::Maker);
        if let Some(maker) = maker.filter(|maker| maker.as_str() == BFT) {
            tell(Fact::Seed(Some(seed(&maker, code.maker().seed, halves.serial()))));
        }
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let halves = Halves::of(code);
        let counter = match secret {
            Secret::Maker(owner) => {
                let seed = seed(owner.name(), code.maker().seed, halves.serial());
                halves.counter(owner.name(), owner.lock(), seed)
            }
            _ => None,
        };
        Some(Remote { serial: halves.serial().into(), button: halves.button(), counter })
    }

    fn make(code: &mut Code, remote: &Remote, secret: &Secret) -> Result<(), Refused> {
        let Secret::Maker(owner) = secret else { return Err(Refused::NoMaker) };
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let button = u32::from(remote.button);
        let serial = remote.serial as u32 & 0x0FFF_FFFF;
        let counter = remote.counter.unwrap_or(0) & 0xFFFF;
        let fixed = button << 28 | serial;
        let seed = seed(owner.name(), code.maker().seed, serial);
        let hopping = match (owner.name().as_str(), *owner.lock()) {
            (BFT, _) if remote.button == TEACHING => seed,
            ("Aprimatic", _) if remote.button == TEACHING => 0x1A2B_3C4D,
            ("Dea_Mio", _) if remote.button == TEACHING => 0,
            ("AN-Motors", _) => ((counter & 0xFF) * 0x0101_0000) | button << 12 | 0x404,
            (_, Lock::Open) => counter << 16 | button << 12,
            (_, Lock::Key(learning, key)) => {
                let plain = button << 28 | discriminator(owner.name(), serial) << 16 | counter;
                encrypt(plain, key_of_remote(learning, key, fixed, seed).ok_or(Refused::NoMaker)?)
            }
        };
        let key = u64::from(fixed) << 32 | u64::from(hopping);
        code.set_key(bits::reversed(key, BITS.into()));
        Ok(())
    }

    fn button(button: u8, key: Key, secret: &Secret) -> Option<u8> {
        let last = match name(secret) {
            BFT | "Aprimatic" | "Dea_Mio" | "NICE_MHOUSE" => 0xF,
            "FAAC_RC,XT" | "Monarch" | "NICE_Smilo" => 0xB,
            "Novoferm" => 0x9,
            "EcoStar" => 0x6,
            "AN-Motors" => 0xC,
            _ => 0xA,
        };
        Some(match (key, button) {
            (Key::Ok, _) => button,
            (Key::Up, 0x1) => 0x2,
            (Key::Up, _) => 0x1,
            (Key::Down, 0x4) => last,
            (Key::Down, _) => 0x4,
            (Key::Left, 0x8) => 0x2,
            (Key::Left, _) => 0x8,
            (Key::Right, 0x1 | 0x2 | 0x8) => last,
            (Key::Right, _) => 0x2,
        })
    }

    fn count(counter: u32, press: &Press) -> u32 {
        match press.mode {
            0 => next(counter, press.step),
            1 => next(counter, Step::AroundZero),
            2 => next(counter, Step::By(0x3333)),
            3 => around(counter, [0x8006, 0x8007, 0x0006, 0x0007]),
            4 => around(counter, [0x807B, 0x807C, 0x007B, 0x007C]),
            5 if counter == 0xFFFF => 0,
            5 => 0xFFFF,
            _ => counter,
        }
    }

    fn keeps_counter(button: u8, _key: Key, secret: &Secret) -> bool {
        button == TEACHING && matches!(name(secret), BFT | "Aprimatic" | "Dea_Mio")
    }

    fn blank(code: &mut Code) -> Result<(), Refused> {
        code.set_extra(Extra::Maker(Maker::default()));
        Ok(())
    }

    fn owner_without_key(code: &Code) -> Option<Owner> {
        if let Some(name) = code.maker().name {
            return is_open(&name).then(|| Owner::new(name, Lock::Open));
        }
        let Halves { fixed, hopping } = Halves::of(code);
        if hopping >> 12 & 0xF != fixed >> 28 {
            return None;
        }
        match hopping & 0xFFF {
            0x404 if hopping >> 24 == hopping >> 16 & 0xFF => Some(Owner::AN_MOTORS),
            0x000 => Some(Owner::HCS101),
            _ => None,
        }
    }

    fn owner(code: &Code, key: &MakerKey) -> Option<Owner> {
        let halves = Halves::of(code);
        let seed = seed(&key.name, code.maker().seed, halves.serial());
        let fits = |lock: &Lock| halves.counter(&key.name, lock, seed).is_some();
        let lock = match key.learning {
            // It has a protocol of its own.
            Learning::Faac => return None,
            Learning::Unknown => {
                const LEARNINGS: [Learning; 4] =
                    [Learning::Simple, Learning::Normal, Learning::Secure, Learning::MagicXor];
                // Some keys were written down with their bytes the other way round.
                let locks = LEARNINGS
                    .into_iter()
                    .flat_map(|learning| [Lock::Key(learning, key.key), Lock::Key(learning, key.key.swap_bytes())]);
                locks.into_iter().find(fits)?
            }
            learning => Some(Lock::Key(learning, key.key)).filter(fits)?,
        };
        Some(Owner::new(key.name, lock))
    }

    fn owned(code: &mut Code, owner: Option<&Owner>) {
        let before = code.maker();
        let maker = match owner {
            Some(owner) => {
                let is_bft = owner.name().as_str() == BFT;
                let seed =
                    if is_bft { Some(seed(owner.name(), before.seed, Halves::of(code).serial())) } else { before.seed };
                Maker { name: Some(*owner.name()), seed }
            }
            None => Maker { name: before.name.or(Some(Name::UNKNOWN)), ..before },
        };
        code.set_extra(Extra::Maker(maker));
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.times(11, &[HEADER, Pulse::low(HEADER.length())])
            .or_else(|| find.pulses(&[HEADER, HEADER_END]))
            .or_else(|| PAIRS.send(&mut find, code.key(), BITS))
            // Two more bits, of which the receiver only hears the first.
            .or_else(|| PAIRS.send(&mut find, 1, 1))
            .or_else(|| find.pulses(&[HEADER, Pulse::low(16_000)]))
    }
}
