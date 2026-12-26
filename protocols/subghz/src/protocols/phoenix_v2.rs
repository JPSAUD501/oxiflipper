// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Kind, Listener};
use crate::sender::Find;
use crate::{Code, Fact, Key, Protocol, Refused, Remote, Secret};

/// The second version of the remotes of Phoenix, with a counter that is mixed with the serial. No secret is needed.
#[derive(Debug)]
pub(crate) struct PhoenixV2;

const BITS: u8 = 52;
/// The number has a digit more than what is sent, so the last one of the serial is always 0 in what is heard.
const PARTS: u32 = 56;
const SHORT: Span = Span::new(427, 100);
const LONG: Span = Span::new(853, 300);
const PAIRS: Pairs =
    Pairs { first: Level::Low, zero: [LONG, SHORT], one: [SHORT, LONG], end: End::First(4370), kept: u8::MAX };
const HEADER: Pulse = Pulse::low(25_620);
const START: Pulse = Pulse::high(2562);

#[derive(Clone, Copy, Default, Debug)]
pub(crate) enum Ears {
    #[default]
    Waiting,
    Start,
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        match self {
            Self::Waiting if pulse.level() == Level::Low && pulse.is_near(HEADER.length(), 3000) => *self = Self::Start,
            Self::Waiting => {}
            Self::Start if pulse.is_near(START.length(), 400) => *self = Self::Reading(Reading::default()),
            Self::Start => *self = Self::Waiting,
            Self::Reading(reading) => match PAIRS.hear(reading, pulse) {
                Heard::More => {}
                Heard::Wrong => *self = Self::Waiting,
                Heard::End(bits) if bits.count() == BITS => {
                    *self = Self::Waiting;
                    return Some(Code::heard(Protocol::PhoenixV2, BITS.into(), bits.number()));
                }
                // What ends a code is the header of the next one.
                Heard::End(_) => *self = Self::Start,
            },
        }
        None
    }
}

/// Mixes a counter with the first two bytes of a serial.
fn hide(counter: u16, serial: u32) -> u16 {
    let [first, second, ..] = serial.to_be_bytes();
    let [mut high, mut low] = counter.to_be_bytes();
    for _ in 0..16 {
        let top = high & 0x80;
        if top == 0 {
            (high, low) = (high ^ second, low ^ first);
        }
        (high, low) = (high << 1 | low & 1, low >> 1 | top);
    }
    u16::from_be_bytes([low, high])
}

fn show(hidden: u16, serial: u32) -> u16 {
    let [first, second, ..] = serial.to_be_bytes();
    let [mut low, mut high] = hidden.to_be_bytes();
    for _ in 0..16 {
        let top = low & 0x80;
        (high, low) = (high >> 1 | top, low << 1 | high & 1);
        if top == 0 {
            (high, low) = ((high ^ second) & 0x7F, low ^ first);
        }
    }
    u16::from_be_bytes([high, low])
}

fn read(code: &Code) -> Remote {
    let parts = bits::reversed(code.key(), PARTS);
    let serial = parts as u32;
    let counter = show((parts >> 40) as u16, serial);
    Remote { serial: serial.into(), button: (parts >> 32) as u8 & 0xF, counter: Some(counter.into()) }
}

impl Kind for PhoenixV2 {
    type Listener = Ears;
    type Frame = u64;

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let remote = read(code);
        tell(Fact::Serial(remote.serial));
        tell(Fact::Button(remote.button, None));
        remote.counter.map(Fact::Counter).into_iter().for_each(tell);
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(read(code))
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        if remote.button > 0xF {
            return Err(Refused::NoSuchButton);
        }
        let serial = remote.serial as u32;
        let hidden = hide(remote.counter.unwrap_or(0) as u16, serial);
        let parts = u64::from(hidden) << 40 | u64::from(remote.button) << 32 | u64::from(serial);
        Ok(code.with_key(bits::reversed(parts, PARTS)))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        let [up, down, left, right] = match button {
            1 => [2, 4, 8, 3],
            2 => [1, 4, 8, 3],
            4 => [1, 2, 8, 3],
            8 => [1, 4, 2, 3],
            3 => [1, 4, 8, 2],
            _ => return None,
        };
        Some(match key {
            Key::Ok => button,
            Key::Up => up,
            Key::Down => down,
            Key::Left => left,
            Key::Right => right,
        })
    }

    fn blank(bits: u16) -> Option<Code> {
        Self::fits(bits).then_some(Code::heard(Protocol::PhoenixV2, bits, 0))
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<u64, Refused> {
        Ok(code.key())
    }

    fn pulse(key: &u64, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.pulses(&[HEADER, START]).or_else(|| PAIRS.send(&mut find, *key, BITS))
    }
}
