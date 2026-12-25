// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{self as signal, Level, Manchester, Pulse, Width};

use crate::Message;
use crate::code::{Bits, Code, Family, Held};

/// After a silence as long as this one, in microseconds, whoever listens calls `silence`. Upstream waits as long.
pub const SILENCE: u32 = 150_000;

/// How far a pulse may be from what it should be. A receiver makes marks longer and spaces shorter, or the reverse.
const LEAD_TOLERANCE: u32 = 200;
const BIT_TOLERANCE: u32 = 120;

/// Hears all protocols at once.
#[derive(Clone, Debug)]
pub struct Decoder {
    listeners: [Listener; 8],
    level: Option<Level>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub message: Message,
    /// The key is still down. SIRC, Kaseikyo, RCA and Pioneer cannot tell it from another press.
    pub is_repeat: bool,
}

/// Hears the protocols of one family.
#[derive(Clone, Debug)]
struct Listener {
    family: Family,
    state: State,
    /// The last message, with the bit that changes with each press. It is forgotten when something else was heard.
    last: Option<(Message, Option<bool>)>,
    /// How many pulses of the short code that says that the key is held were heard, when it may come.
    short: Option<usize>,
}

#[derive(Clone, Debug)]
enum State {
    Waiting,
    /// The mark that a code starts with was heard, and now comes its space.
    Lead,
    Reading {
        code: Code,
        halves: Manchester,
    },
}

/// The pulse does not belong to the code.
struct Unexpected;

impl Default for Decoder {
    fn default() -> Self {
        Self { listeners: Family::ALL.map(Listener::new), level: None }
    }
}

impl signal::Decoder for Decoder {
    type Found = Found;

    fn feed(&mut self, pulse: Pulse) -> Option<Found> {
        if self.level.replace(pulse.level()) == Some(pulse.level()) {
            self.reset();
            self.level = Some(pulse.level());
        }
        // Each one has to hear the pulse, also after another has found something.
        self.listeners.iter_mut().fold(None, |found, listener| {
            let new = listener.feed(pulse);
            found.or(new)
        })
    }

    fn silence(&mut self) -> Option<Found> {
        self.listeners.iter_mut().fold(None, |found, listener| {
            let new = listener.conclude();
            found.or(new)
        })
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Listener {
    fn new(family: Family) -> Self {
        Self { family, state: State::Waiting, last: None, short: None }
    }

    fn feed(&mut self, pulse: Pulse) -> Option<Found> {
        let found = self.hear(pulse);
        if self.hear_short(pulse) {
            self.state = State::Waiting;
            return self.last.map(|(message, _)| Found { message, is_repeat: true });
        }
        found
    }

    fn hear(&mut self, pulse: Pulse) -> Option<Found> {
        let shape = self.family.shape();
        if let State::Reading { code, halves } = &mut self.state {
            if pulse.level() == Level::Low && pulse.length() > shape.split && shape.counts.contains(&code.count) {
                return self.conclude();
            }
            if read(&shape.bits, shape.counts[0], code, halves, pulse).is_ok() {
                return None;
            }
            self.last = None;
            self.state = State::Waiting;
            // Without a lead, this pulse would start a code that starts in the middle.
            shape.lead?;
        }
        self.state = match (shape.lead, &self.state, pulse.level()) {
            (Some((mark, _)), _, Level::High) if pulse.is_near(mark, LEAD_TOLERANCE) => State::Lead,
            (Some((_, space)), State::Lead, Level::Low) if pulse.is_near(space, LEAD_TOLERANCE) => {
                State::Reading { code: Code::EMPTY, halves: Manchester::BETWEEN_BITS }
            }
            // The first half of the first bit is low, as the silence before it.
            (None, _, Level::High) => {
                let (mut code, mut halves) = (Code { bits: 1, count: 1 }, Manchester::INSIDE_BIT);
                match read(&shape.bits, shape.counts[0], &mut code, &mut halves, pulse) {
                    Ok(()) => State::Reading { code, halves },
                    Err(Unexpected) => {
                        self.last = None;
                        State::Waiting
                    }
                }
            }
            _ => State::Waiting,
        };
        None
    }

    /// The code is over, if it has as many bits as one can have.
    fn conclude(&mut self) -> Option<Found> {
        let State::Reading { code, .. } = self.state else { return None };
        let shape = self.family.shape();
        if !shape.counts.contains(&code.count) {
            return None;
        }
        self.state = State::Waiting;
        let message = self.family.message(code)?;
        let toggle = self.family.toggle(code);
        let is_repeat = toggle.is_some() && self.last == Some((message, toggle));
        self.last = Some((message, toggle));
        self.short = matches!(shape.held, Held::Short { .. }).then_some(0);
        Some(Found { message, is_repeat })
    }

    /// Whether this pulse ends the short code.
    fn hear_short(&mut self, pulse: Pulse) -> bool {
        let (Held::Short { pulses, heard, .. }, Some(count)) = (self.family.shape().held, self.short) else {
            return false;
        };
        let is_right = match count.checked_sub(1) {
            None => pulse.level() == Level::Low && heard.0 < pulse.length() && pulse.length() < heard.1,
            Some(at) => pulse.is_near(pulses[at], if at < 2 { LEAD_TOLERANCE } else { BIT_TOLERANCE }),
        };
        let is_over = is_right && count == pulses.len();
        // Another one may follow it.
        self.short = is_right.then_some(if is_over { 0 } else { count + 1 });
        is_over
    }
}

fn read(bits: &Bits, most: u32, code: &mut Code, halves: &mut Manchester, pulse: Pulse) -> Result<(), Unexpected> {
    let is = |length| pulse.is_near(length, BIT_TOLERANCE);
    let expect = |is_right: bool| if is_right { Ok(()) } else { Err(Unexpected) };
    // Which bit it is, when its length tells.
    let tell = |zero, one| if is(one) { Ok(true) } else { expect(is(zero)).map(|()| false) };

    if pulse.level() == Level::Low && code.count == most {
        return Err(Unexpected);
    }
    match (*bits, pulse.level()) {
        (Bits::Spaces { mark, .. }, Level::High) => expect(is(mark)),
        (Bits::Spaces { zero, one, .. }, Level::Low) | (Bits::Marks { zero, one, .. }, Level::High) => {
            code.push(tell(zero, one)?);
            Ok(())
        }
        (Bits::Marks { space, .. }, Level::Low) => expect(is(space)),
        (Bits::Halves { half, one_starts, wide }, level) => {
            let first = if wide == Some(code.count) {
                // The second half of the bit before it, alone or with the first half of this one, which is two long.
                Some(if tell(half, 3 * half)? { level } else { !level })
            } else if wide.is_some_and(|wide| wide + 1 == code.count) {
                // The two halves of the wide bit. The second may have the first of the next bit with it.
                if is(2 * half) {
                    return Ok(());
                }
                expect(is(half) || is(3 * half))?;
                *halves = Manchester::INSIDE_BIT;
                Some(level)
            } else {
                let width = if tell(half, 2 * half)? { Width::Whole } else { Width::Half };
                halves.feed(level, width).map_err(|_| Unexpected)?
            };
            if let Some(first) = first {
                expect(code.count < most)?;
                code.push(first == one_starts);
            }
            Ok(())
        }
    }
}
