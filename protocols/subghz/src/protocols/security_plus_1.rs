// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::{Found, Kind, Listener};
use crate::count::around;
use crate::sender::Find;
use crate::{Action, Code, Extra, Fact, PinKey, Press, Refused, Remote, Secret, Step as CounterStep};

/// Chamberlain's Security+ 1.0, for the remotes and the keypads of LiftMaster, Craftsman and others.
///
/// A code is two numbers of twenty digits from 0 to 2: one that stays, and the counter with its bits turned around. It
/// comes in two halves with a silence between them. Each has ten digits of both numbers in turns, and those of the first
/// one are hidden by what came before.
#[derive(Debug)]
pub(crate) struct SecurityPlus1;

/// How many digits there are, with the one that says which half it is.
const BITS: u16 = 42;
/// The first one says which half it is.
const DIGITS: u8 = 21;
const SHORT: u32 = 500;
const TOLERANCE: u32 = 100;
/// The silence before each half.
const SILENCES: [u32; 2] = [SHORT * 119, SHORT * 116];
/// The most that twenty digits can say.
const MOST: u32 = 3_u32.pow(20) - 1;
/// The counter starts here when it is over, and in a new remote. Nobody has seen a lower one.
const FIRST_COUNTER: u32 = 0xE600_0000;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    half: Half,
    /// The half before this one, when it was whole.
    other: Option<Half>,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// After the silence before a half.
    Start,
    Low,
    /// With the length of the low pulse before it.
    High(u32),
}

/// What is known of a half while it comes.
#[derive(Clone, Copy, Default, Debug)]
struct Half {
    counter: u16,
    fixed: u16,
    count: u8,
    /// What the next digit of the fixed number is hidden with.
    hidden_with: u8,
    is_second: bool,
}

impl Half {
    fn push(&mut self, digit: u8) {
        if self.count % 2 == 1 {
            self.counter = self.counter * 3 + u16::from(digit);
            self.hidden_with += digit;
        } else {
            self.fixed = self.fixed * 3 + u16::from((digit + 6 - self.hidden_with) % 3);
            self.hidden_with = digit;
        }
        self.count += 1;
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse, found: &mut Found) {
        let is_silence = pulse.is_near(SHORT * 120, TOLERANCE * 120);
        match (self.step, pulse.level()) {
            (Step::Waiting, Level::Low) if is_silence => *self = Self { step: Step::Start, ..Self::default() },
            (Step::Start, Level::High) => {
                let is_second = pulse.is_near(SHORT * 3, TOLERANCE);
                let is_half = is_second || pulse.is_near(SHORT, TOLERANCE);
                self.half = Half { count: 1, is_second, ..Half::default() };
                self.step = if is_half { Step::Low } else { Step::Waiting };
            }
            (Step::Low, Level::Low) if is_silence => {
                self.step = Step::Start;
                let half = Some(self.half).filter(|half| half.count == DIGITS);
                let other = core::mem::replace(&mut self.other, half);
                if let (Some(half), Some(other)) = (half, other)
                    && half.is_second != other.is_second
                {
                    self.other = None;
                    found.code(BITS as u8, if half.is_second { join(other, half) } else { join(half, other) });
                }
            }
            (Step::Low, Level::Low) if self.half.count < DIGITS => self.step = Step::High(pulse.length()),
            (Step::High(low), Level::High) => {
                let is = |pulse: Pulse, part| pulse.is_near(SHORT * part, TOLERANCE * part);
                let digit = (0..3).find(|digit| is(Pulse::low(low), 3 - digit) && is(pulse, 1 + digit));
                self.step = digit.map_or(Step::Waiting, |digit| {
                    self.half.push(digit as u8);
                    Step::Low
                });
            }
            _ => self.step = Step::Waiting,
        }
    }

    /// Another protocol may find something in the silence between the halves, and that does not end this code.
    fn reset(&mut self) {}
}

fn join(first: Half, second: Half) -> u64 {
    // Ten digits fit in 16 bits, and twenty in 32.
    let whole = |first: u16, second: u16| u32::from(first) * 3_u32.pow(10) + u32::from(second);
    let counter = whole(first.counter, second.counter).reverse_bits();
    key(whole(first.fixed, second.fixed), counter)
}

fn key(fixed: u32, counter: u32) -> u64 {
    u64::from(fixed) << 32 | u64::from(counter)
}

/// The number that stays: which button it is, what kind of remote, and then its serial.
const fn fixed(code: &Code) -> u32 {
    (code.key() >> 32) as u32
}

/// The number that the digits of a counter are. None when there are not enough of them for it.
fn digits(counter: u32) -> Option<u32> {
    Some(counter.reverse_bits()).filter(|number| *number <= MOST)
}

impl Kind for SecurityPlus1 {
    type Listener = Ears;

    fn facts(code: &Code, _secret: &Secret, _remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        let fixed = fixed(code);
        let part = |from: u32, count: u32| fixed / 3_u32.pow(from) % 3_u32.pow(count);
        let button = part(0, 1) as u8;
        let identity = [part(1, 1) as u8, part(2, 1) as u8];
        tell(Fact::Identity(identity));
        if identity[1] == 0 {
            tell(Fact::serial(part(3, 7).into()));
            tell(Fact::Button(button, None));
            match part(10, 9) as u16 {
                pin @ ..=9999 => tell(Fact::Pin(pin)),
                ..=11_029 => tell(Fact::PinKey(PinKey::Enter)),
                _ => {}
            }
            match part(19, 1) {
                1 => tell(Fact::PinKey(PinKey::Hash)),
                2 => tell(Fact::PinKey(PinKey::Star)),
                _ => {}
            }
        } else {
            let action = [Action::Middle, Action::Left, Action::Right].get(usize::from(button)).copied();
            tell(Fact::serial((fixed / 27).into()));
            tell(Fact::Button(button, action));
        }
        tell(Fact::Counter(code.key() as u32));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let fixed = fixed(code);
        Some(Remote { serial: (fixed / 27).into(), button: (fixed % 3) as u8, counter: Some(code.key() as u32) })
    }

    fn make(code: &mut Code, remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        if remote.button > 2 {
            return Err(Refused::NoSuchButton);
        }
        let kind = fixed(code) % 27 / 3 * 3;
        let fixed = remote.serial.saturating_mul(27).saturating_add((kind + u32::from(remote.button)).into());
        let fixed = u32::try_from(fixed).ok().filter(|fixed| *fixed <= MOST).ok_or(Refused::CannotBeSent)?;
        code.set_key(key(fixed, remote.counter.unwrap_or(0)));
        code.set_extra(Extra::None);
        Ok(())
    }

    fn count(counter: u32, press: &Press) -> u32 {
        let step = match press.step {
            CounterStep::AroundZero => {
                return around(counter, [u32::MAX - 3, u32::MAX - 1, FIRST_COUNTER, FIRST_COUNTER + 2]);
            }
            CounterStep::By(_) if counter == 0 => return FIRST_COUNTER,
            // Its remotes count by two.
            CounterStep::By(1) => 2,
            CounterStep::By(step) => step,
        };
        let next = counter.checked_add_signed(step).and_then(|next| match digits(next) {
            Some(_) => Some(next),
            // Only an odd number can be like that, so the one after it can be sent.
            None => next.checked_add_signed(step.signum()),
        });
        next.unwrap_or(FIRST_COUNTER)
    }

    /// A remote and not a keypad.
    fn blank(code: &mut Code) -> Result<(), Refused> {
        code.set_key(key(9 + 3, 0));
        Ok(())
    }

    /// Its pulses come from the digits of both halves, which take too long to work out for each. So these are in the key
    /// and beside it then, as they are sent, in two bits each, the first one the highest.
    fn ready(code: &mut Code, _secret: &Secret) -> Result<(), Refused> {
        let fixed = Some(fixed(code)).filter(|fixed| *fixed <= MOST).ok_or(Refused::CannotBeSent)?;
        let counter = digits(code.key() as u32).ok_or(Refused::CannotBeSent)?;
        let digit = |number: u32, at: u32| u64::from(number / 3_u32.pow(at) % 3);
        let half = |last: u32| {
            let digits = (last..last + 10).rev().fold((0, 0), |(said, hidden_with), at| {
                let counter = digit(counter, at);
                let hidden = (hidden_with + counter + digit(fixed, at)) % 3;
                (said << 4 | counter << 2 | hidden, hidden)
            });
            digits.0
        };
        let halves = [half(10), half(0)];
        code.set_key(halves[0]);
        code.set_extra(Extra::Rest(halves[1]));
        Ok(())
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let Extra::Rest(rest) = *code.extra() else { return None };
        let mut find = Find(at);
        [code.key(), rest].iter().zip(SILENCES).zip([SHORT, SHORT * 3]).find_map(|((digits, silence), start)| {
            find.pulses(&[Pulse::low(silence), Pulse::high(start)]).or_else(|| {
                let digit = (digits >> 38_u32.saturating_sub(find.0 / 2 * 2) & 3) as u32;
                find.times(20, &[Pulse::low(SHORT * (3 - digit)), Pulse::high(SHORT * (1 + digit))])
            })
        })
    }
}
