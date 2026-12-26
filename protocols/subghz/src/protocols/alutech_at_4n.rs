// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::rolling::{LongBits, crc8, is_short_first, other_button};
use super::{Kind, Listener};
use crate::remote::{around, next};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Key, Press, Protocol, Refused, Remote, Secret, Step};

/// Alutech's AT-4N, which encrypts everything that it says, with a checksum after it.
///
/// The numbers of the cipher are on the card, because they are Alutech's.
#[derive(Debug)]
pub(crate) struct AlutechAt4n;

const KEY_BITS: u8 = 64;
const BITS: u8 = KEY_BITS + 8;
const SHORT: u32 = 400;
const LONG: u32 = 800;
const TOLERANCE: u32 = 140;
/// The least short pulses that have to come before a code.
const LEAST_HEADER: u8 = 3;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Listening,
    /// How many short pulses came.
    header: u8,
    bits: LongBits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Listening {
    #[default]
    Waiting,
    /// After a high pulse of the header.
    Header,
    High,
    /// With the length of the high pulse before it.
    Low(u32),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_short = pulse.is_near(SHORT, TOLERANCE);
        match (self.step, pulse.level()) {
            (Listening::Waiting, Level::High) if is_short => {
                self.header = self.header.saturating_add(1);
                self.step = Listening::Header;
            }
            (Listening::Waiting, _) => {}
            (Listening::Header, Level::Low) if is_short => self.step = Listening::Waiting,
            (Listening::Header, Level::Low)
                if self.header >= LEAST_HEADER && pulse.is_near(SHORT * 10, TOLERANCE * 10) =>
            {
                *self = Self { step: Listening::High, ..Self::default() };
            }
            (Listening::High, Level::High) => self.step = Listening::Low(pulse.length()),
            (Listening::Low(high), Level::Low) => {
                let is_end = pulse.length() >= SHORT * 2 + TOLERANCE;
                // The last low pulse is a part of the silence, so its high one has to be enough.
                let low = match is_end {
                    true if Pulse::high(high).is_near(SHORT, TOLERANCE) => Pulse::low(LONG),
                    true => Pulse::low(SHORT),
                    false => pulse,
                };
                let Some(bit) = is_short_first(high, low, (SHORT, TOLERANCE), (LONG, TOLERANCE * 2)) else {
                    self.reset();
                    return None;
                };
                self.bits.push(bit);
                self.step = Listening::High;
                if is_end {
                    let bits = core::mem::take(self).bits;
                    return (bits.count() == BITS).then(|| {
                        let key = bits.before() << (KEY_BITS - 8) | bits.number() >> 8;
                        Code::heard(Protocol::AlutechAt4n, BITS.into(), key).with(Extra::Checksum(bits.number() as u8))
                    });
                }
            }
            _ => self.reset(),
        }
        None
    }
}

/// The numbers of the cipher, which is the one that is called TEA with constants that Alutech chose.
#[derive(Clone, Copy, Debug)]
struct Cipher {
    last_sum: u32,
    first: [u32; 2],
    backward: u32,
    second: [u32; 2],
    forward: u32,
}

impl Cipher {
    /// It has 32 rounds. A table that is not Alutech's could have it go on forever, so that there are more says that the
    /// table is a wrong one.
    const MOST_ROUNDS: u32 = 256;

    fn of(secret: &Secret) -> Result<Self, Refused> {
        let Secret::Table(table) = secret else { return Err(Refused::NoTable) };
        let word =
            |at: usize| u32::from_be_bytes([table[at * 4], table[at * 4 + 1], table[at * 4 + 2], table[at * 4 + 3]]);
        Ok(Self {
            last_sum: word(0),
            first: [word(1), word(2)],
            backward: word(3),
            second: [word(4), word(5)],
            forward: word(6),
        })
    }

    fn mix(half: u32, [a, b]: [u32; 2], sum: u32) -> u32 {
        (half << 4).wrapping_add(a) ^ (half >> 5).wrapping_add(b) ^ half.wrapping_add(sum)
    }

    fn encrypt(&self, plain: u64) -> Option<u64> {
        let (mut high, mut low) = ((plain >> 32) as u32, plain as u32);
        let mut sum = 0_u32;
        for _ in 0..Self::MOST_ROUNDS {
            sum = sum.wrapping_add(self.forward);
            high = high.wrapping_add(Self::mix(low, self.second, sum));
            low = low.wrapping_add(Self::mix(high, self.first, sum));
            if sum == self.last_sum {
                return Some(u64::from(high) << 32 | u64::from(low));
            }
        }
        None
    }

    fn decrypt(&self, hidden: u64) -> Option<u64> {
        let (mut high, mut low) = ((hidden >> 32) as u32, hidden as u32);
        let mut sum = self.last_sum;
        for _ in 0..Self::MOST_ROUNDS {
            low = low.wrapping_sub(Self::mix(high, self.first, sum));
            high = high.wrapping_sub(Self::mix(low, self.second, sum));
            sum = sum.wrapping_add(self.backward);
            if sum == 0 {
                return Some(u64::from(high) << 32 | u64::from(low));
            }
        }
        None
    }
}

/// The bytes of a key, or a checksum, as they are in the remote, which sends the lowest bit of each first.
fn turned(key: u64) -> u64 {
    key.reverse_bits().swap_bytes()
}

fn checksum(hidden: u64) -> u8 {
    crc8(0xFF, 0x31, &hidden.to_be_bytes()).reverse_bits()
}

/// It is in the plain text, and says whether the table was the right one.
fn check(counter: u16) -> u8 {
    !crc8(0, 0x31, &[counter as u8])
}

impl Kind for AlutechAt4n {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if let Some(Remote { serial, button, counter }) = Self::remote(code, secret) {
            tell(Fact::Serial(serial));
            tell(Fact::Button(button, None));
            counter.map(Fact::Counter).into_iter().for_each(&mut *tell);
        }
        if let Extra::Checksum(said) = code.extra() {
            tell(Fact::Checksum(*said, Some(checksum(turned(code.key())) == *said)));
        }
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let hidden = turned(code.key());
        if *code.extra() != Extra::Checksum(checksum(hidden)) {
            return None;
        }
        let [button, c0, c1, s0, s1, s2, s3, said] = Cipher::of(secret).ok()?.decrypt(hidden)?.to_be_bytes();
        let counter = u16::from_le_bytes([c0, c1]);
        (said == check(counter)).then(|| Remote {
            serial: u32::from_le_bytes([s0, s1, s2, s3]).into(),
            button,
            counter: Some(counter.into()),
        })
    }

    fn make(code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let counter = remote.counter.unwrap_or(0) as u16;
        let [c0, c1] = counter.to_le_bytes();
        let [s0, s1, s2, s3] = (remote.serial as u32).to_le_bytes();
        let plain = u64::from_be_bytes([remote.button, c0, c1, s0, s1, s2, s3, check(counter)]);
        let hidden = Cipher::of(secret)?.encrypt(plain).ok_or(Refused::NoTable)?;
        Ok(code.with_key(turned(hidden)).with(Extra::Checksum(checksum(hidden))))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        match (key, button) {
            (Key::Down, 0x44) => Some(0xFF),
            (Key::Right, 0x44) => Some(0x22),
            _ => other_button(button, key, &[0x11, 0x44, 0x33, 0xFF], 0x22),
        }
    }

    fn count(counter: u32, press: &Press) -> u32 {
        match press.mode {
            0 => next(counter, press.step),
            1 => next(counter, Step::AroundZero),
            _ => around(counter, [0, 1, 2, 3, 4, 5]),
        }
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then(|| Code::heard(Protocol::AlutechAt4n, bits, 0).with(Extra::Checksum(0)))
    }

    fn frame(code: &Code, secret: &Secret) -> Result<Code, Refused> {
        Cipher::of(secret).map(|_| *code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        const ZERO: [Pulse; 2] = [Pulse::high(LONG), Pulse::low(SHORT)];
        const ONE: [Pulse; 2] = [Pulse::high(SHORT), Pulse::low(LONG)];
        let Extra::Checksum(checksum) = code.extra() else { return None };
        let mut find = Find(at);
        find.times(11, &[Pulse::high(SHORT), Pulse::low(SHORT)])
            .or_else(|| find.pulses(&[Pulse::high(SHORT), Pulse::low(SHORT * 10)]))
            .or_else(|| find.pairs(code.key(), KEY_BITS.into(), ZERO, ONE))
            .or_else(|| find.pairs((*checksum).into(), 8, ZERO, ONE))
            .or_else(|| find.pulses(&[Pulse::low(LONG * 20)]))
    }
}
