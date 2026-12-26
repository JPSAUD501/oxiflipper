// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Bits, Kind, Listener};
use crate::sender::Find;
use crate::{Action, Channel, Code, Fact, Protocol, Refused, Secret};

/// Sockets and dimmers for the wall.
///
/// A bit is four pulses: high, low, high, low. One of the low ones is long, and which one says what bit it is. Where the
/// code has a brightness, both of them are short in the place where it says on or off otherwise.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct IntertechnoV3;

const BITS: u8 = 32;
const BITS_WITH_BRIGHTNESS: u8 = 36;
/// The place of the bit with two short pulses, from the first one.
const NEITHER: u8 = 27;
const SHORT: u32 = 275;
const LONG: u32 = 1375;
const TOLERANCE: u32 = 150;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    bits: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    Start,
    StartLow,
    High(Half),
    Low(Half),
}

/// How much of a bit is over: nothing, or its first two pulses, with whether the low one was long.
type Half = Option<bool>;

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_short = pulse.is_near(SHORT, TOLERANCE);
        let is_long = pulse.is_near(LONG, TOLERANCE * 2);
        let is_high = pulse.level() == Level::High;
        self.step = match self.step {
            Step::Start if is_high && is_short => Step::StartLow,
            Step::StartLow if pulse.is_near(SHORT * 10, TOLERANCE * 3) => {
                self.bits = Bits::EMPTY;
                Step::High(None)
            }
            Step::High(half) if is_short => Step::Low(half),
            Step::Low(None) if pulse.length() >= SHORT * 11 => {
                let bits = self.bits;
                if matches!(bits.count(), BITS | BITS_WITH_BRIGHTNESS) {
                    self.reset();
                    return Some(Code::heard(Protocol::IntertechnoV3, bits.count().into(), bits.number()));
                }
                Step::Start
            }
            Step::Low(None) if is_short || is_long => Step::High(Some(is_long)),
            Step::Low(Some(first)) if is_short || is_long => {
                self.bits.push(first);
                let is_bit = first != is_long || !first && self.bits.count() == NEITHER + 1;
                if is_bit { Step::High(None) } else { Step::Waiting }
            }
            _ if !is_high && pulse.is_near(SHORT * 37, TOLERANCE * 15) => Step::Start,
            _ => Step::Waiting,
        };
        None
    }
}

impl Kind for IntertechnoV3 {
    type Listener = Ears;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS.into() || bits == BITS_WITH_BRIGHTNESS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let has_brightness = code.bits() == BITS_WITH_BRIGHTNESS.into();
        let (key, brightness) = if has_brightness { (code.key() >> 4, code.key() & 0xF) } else { (code.key(), 0) };
        tell(Fact::Serial(key >> 6 & 0x3FF_FFFF));
        let is_for_all = key >> 5 & 1 == 1;
        tell(Fact::Channel(if is_for_all { Channel::All } else { Channel::Number(!key as u8 & 0xF) }));
        if has_brightness {
            // In 15 steps.
            tell(Fact::Dim((brightness * 667 / 100) as u8));
        } else {
            let is_on = key >> 4 & 1 == 1;
            tell(Fact::Button(is_on.into(), Some(if is_on { Action::On } else { Action::Off })));
        }
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let short = Pulse::high(SHORT);
        let mut find = Find(at);
        let start = [short, Pulse::low(SHORT * 38), short, Pulse::low(SHORT * 10)];
        if let Some(pulse) = find.pulses(&start) {
            return Some(pulse);
        }
        let place = find.0 / 4;
        let bit = u32::from(code.bits()).checked_sub(place + 1)?;
        let is_one = code.key() >> bit & 1 == 1;
        let is_neither = code.bits() == BITS_WITH_BRIGHTNESS.into() && place == NEITHER.into();
        let is_long = |is_second: bool| is_one != is_second && !is_neither;
        Some(match find.0 % 4 {
            at @ (1 | 3) => Pulse::low(if is_long(at == 3) { LONG } else { SHORT }),
            _ => short,
        })
    }
}
