// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::rolling::{LongBits, is_short_first, other_button};
use super::{Kind, Listener};
use crate::remote::{around, next};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Key, Model, Press, Protocol, Refused, Remote, Secret};

/// Nice's FloR-S, and Nice One, which says the same with a checksum after it.
///
/// A table of 32 bytes hides the counter and the serial. It is on the card, because it is Nice's. While a button is held,
/// each code has another number from 0 to 15 in it.
#[derive(Debug)]
pub(crate) struct NiceFlorS;

const BITS: u16 = 52;
/// Those that only Nice One has.
const MORE_BITS: u16 = 20;
const ONE_BITS: u16 = BITS + MORE_BITS;
const SHORT: u32 = 500;
const LONG: u32 = 1000;
const TOLERANCE: u32 = 300;
const EDGE: u32 = 1500;
/// The hidden part of a code. The button and the number come before it.
const HIDDEN_BITS: u32 = 44;
const HIDDEN: u64 = (1 << HIDDEN_BITS) - 1;
/// How many codes a press sends, each with the next number.
const CODES: u8 = 16;
const NUMBER_OF_NEW: u8 = 3;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    bits: LongBits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    StartHigh,
    StartLow,
    High,
    /// With the length of the high pulse before it.
    Low(u32),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_edge = pulse.is_near(EDGE, TOLERANCE * 3);
        self.step = match (self.step, pulse.level()) {
            (Step::Waiting, Level::Low) if pulse.is_near(SHORT * 38, TOLERANCE * 38) => Step::StartHigh,
            (Step::StartHigh, Level::High) if is_edge => Step::StartLow,
            (Step::StartLow, Level::Low) if is_edge => {
                self.bits = LongBits::default();
                Step::High
            }
            (Step::High, Level::High) if pulse.is_near(EDGE, TOLERANCE) => {
                self.step = Step::Waiting;
                return code_of(self.bits);
            }
            (Step::High, Level::High) => Step::Low(pulse.length()),
            (Step::Low(high), Level::Low) => match is_short_first(high, pulse, (SHORT, TOLERANCE), (LONG, TOLERANCE)) {
                Some(is_short) => {
                    self.bits.push(!is_short);
                    Step::High
                }
                None => Step::Waiting,
            },
            _ => Step::Waiting,
        };
        None
    }
}

fn code_of(bits: LongBits) -> Option<Code> {
    let number = bits.number();
    match bits.count().into() {
        BITS => Some(Code::heard(Protocol::NiceFlorS, BITS, number)),
        ONE_BITS => {
            let key = bits.before() << (64 - MORE_BITS) | number >> MORE_BITS;
            let more = number as u32 & 0xF_FFFF;
            Some(Code::heard(Protocol::NiceFlorS, ONE_BITS, key).with(Extra::More(more)))
        }
        _ => None,
    }
}

type Table = [u8; 32];
/// The counter in two bytes, the serial in four, and the lowest byte first.
type Parts = [u8; 6];

const fn table(secret: &Secret) -> Option<&Table> {
    match secret {
        Secret::Table(table) => Some(table),
        _ => None,
    }
}

/// Both steps of the cipher undo themselves when they come in the opposite order.
#[derive(Clone, Copy, Debug)]
enum Mix {
    Low,
    High,
}

impl Mix {
    fn apply(self, parts: &mut Parts, table: &Table) {
        let [first, rest @ ..] = parts;
        let (key, own) = match self {
            Self::Low => (table[usize::from(*first & 0x1F)], 0xE0),
            Self::High => (table[usize::from(*first >> 3)].wrapping_add(0x25), 0x07),
        };
        rest.iter_mut().for_each(|part| *part ^= key);
        *first ^= key & own;
    }
}

fn apply(parts: &mut Parts, table: &Table, order: [Mix; 2]) {
    order.iter().for_each(|mix| mix.apply(parts, table));
    parts.swap(0, 1);
    order.iter().for_each(|mix| mix.apply(parts, table));
}

fn hide(counter: u16, serial: u32, table: &Table) -> u64 {
    let [c0, c1] = counter.to_le_bytes();
    let [s0, s1, s2, s3] = serial.to_le_bytes();
    let mut parts = [c0, c1, s0, s1, s2, s3];
    apply(&mut parts, table, [Mix::Low, Mix::High]);
    let [p0, p1, p2, p3, p4, p5] = parts;
    !u64::from_le_bytes([p2, p3, p4, p1, p0, p5, 0, 0]) & HIDDEN
}

fn show(hidden: u64, table: &Table) -> (u16, u32) {
    let [h0, h1, h2, h3, h4, h5, ..] = (!hidden & HIDDEN).to_le_bytes();
    let mut parts = [h4, h3, h0, h1, h2, h5];
    apply(&mut parts, table, [Mix::High, Mix::Low]);
    let [c0, c1, s0, s1, s2, s3] = parts;
    (u16::from_le_bytes([c0, c1]), u32::from_le_bytes([s0, s1, s2, s3]) & 0x0FFF_FFFF)
}

/// In front of the hidden part: the button, and which code of the press this is.
fn with_number(hidden: u64, button: u8, number: u8) -> u64 {
    u64::from(button << 4 | (0xF ^ button ^ number) & 0xF) << HIDDEN_BITS | hidden & HIDDEN
}

fn button(key: u64) -> u8 {
    (key >> (HIDDEN_BITS + 4) & 0xF) as u8
}

/// The last bits of Nice One: the number again, whether the button is still held, and a checksum.
fn more(key: u64, number: u8, is_held: bool) -> u32 {
    let first = if number < 4 { 0x8F } else { 0x80 } ^ number;
    let said = u32::from(first) << 4 | u32::from(first & 0xF ^ u8::from(is_held));
    let key = with_number(key, button(key), number);
    said << 8 | u32::from(checksum(key << 12 | u64::from(said)))
}

fn checksum(said: u64) -> u8 {
    let crc = (0..64).rev().fold(0xFF_u8, |crc, at| {
        let is_odd = u64::from(crc) ^ said >> at;
        crc >> 1 ^ if is_odd & 1 == 1 { 0x97 } else { 0 }
    });
    crc.reverse_bits()
}

/// The code of a press with this number, as upstream sends it: held from the second one on.
fn numbered(code: &Code, number: u8) -> (u64, u32) {
    let key = with_number(code.key(), button(code.key()), number);
    (key, if code.bits() == ONE_BITS { more(key, number, number != 0) } else { 0 })
}

fn with(code: &Code, key: u64, more: u32) -> Code {
    let code = code.with_key(key);
    if code.bits() == ONE_BITS { code.with(Extra::More(more)) } else { code }
}

impl Kind for NiceFlorS {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        matches!(bits, BITS | ONE_BITS)
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        if code.bits() == ONE_BITS {
            tell(Fact::Model(Model::NiceOne));
        }
        let remote = Self::remote(code, secret);
        if let Some(remote) = remote {
            tell(Fact::Serial(remote.serial));
        }
        tell(Fact::Button(button(code.key()), None));
        remote.and_then(|remote| remote.counter).map(Fact::Counter).into_iter().for_each(&mut *tell);
        if let Extra::More(more) = code.extra() {
            let said = *more as u8;
            let is_right = checksum(code.key() << 12 | u64::from(more >> 8 & 0xFFF)) == said;
            tell(Fact::Checksum(said, Some(is_right)));
        }
    }

    fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
        let (counter, serial) = show(code.key(), table(secret)?);
        Some(Remote { serial: serial.into(), button: button(code.key()), counter: Some(counter.into()) })
    }

    /// A new one has the number that upstream gives it, and here its checksum too.
    fn make(code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let table = table(secret).ok_or(Refused::NoTable)?;
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let hidden = hide(remote.counter.unwrap_or(0) as u16, remote.serial as u32 & 0x0FFF_FFFF, table);
        let (key, more) = numbered(&code.with_key(with_number(hidden, remote.button, 0)), NUMBER_OF_NEW);
        Ok(with(code, key, more))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        other_button(button, key, &[0x1, 0x4, 0x8, 0x3], 0x2)
    }

    fn count(counter: u32, press: &Press) -> u32 {
        match press.mode {
            0 => next(counter, press.step),
            1 => around(counter, [0xFFFE, 0x0001]),
            _ => around(counter, [0x0000, 0x0001]),
        }
    }

    fn after(code: &Code) -> Code {
        let (key, more) = numbered(code, CODES - 1);
        with(code, key, more)
    }

    fn of_press(code: &Code) -> Code {
        with(code, with_number(code.key(), button(code.key()), 0), 0)
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then(|| Code::heard(Protocol::NiceFlorS, bits, 0))
    }

    fn frame(code: &Code, secret: &Secret) -> Result<Code, Refused> {
        table(secret).map(|_| *code).ok_or(Refused::NoTable)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        const ZERO: [Pulse; 2] = [Pulse::high(SHORT), Pulse::low(LONG)];
        const ONE: [Pulse; 2] = [Pulse::high(LONG), Pulse::low(SHORT)];
        let pulses = u32::from(code.bits()) * 2 + 4;
        let number = u8::try_from(at / pulses).ok().filter(|number| *number < CODES)?;
        let (key, more) = numbered(code, number);
        let mut find = Find(at % pulses);
        find.pulses(&[Pulse::low(SHORT * 37), Pulse::high(EDGE), Pulse::low(EDGE)])
            .or_else(|| find.pairs(key, BITS.into(), ZERO, ONE))
            .or_else(|| find.pairs(more.into(), u32::from(code.bits() - BITS), ZERO, ONE))
            .or_else(|| find.pulses(&[Pulse::high(EDGE)]))
    }
}
