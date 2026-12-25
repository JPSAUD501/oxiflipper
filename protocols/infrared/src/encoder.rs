// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{self as signal, Level, Pulse};

use crate::Message;
use crate::code::{Bits, Code, Family, Gap, Held, Shape};

/// The pulses of a message, with the silence that has to come before them.
#[derive(Clone, Debug)]
pub struct Encoder {
    shape: &'static Shape,
    code: Code,
    /// The short code that says that the key is held, instead of the whole one.
    short: Option<&'static [u32]>,
    silence: u32,
    /// Which step comes next: the silence, the lead, two for each bit, the end.
    step: u32,
}

impl Encoder {
    /// Two protocols have a bit that changes with each press, so that a receiver can tell another press from a held key.
    /// Whoever sends keeps it from one press to the next.
    pub fn new(message: &Message, is_toggled: bool) -> Self {
        let shape = Family::of(message.protocol()).shape();
        Self { shape, code: Code::of(message, is_toggled), short: None, silence: shape.silence, step: 0 }
    }

    /// One level for a while. Two steps in a row can have the same level.
    fn at(&self, step: u32) -> Option<Pulse> {
        let Some(step) = step.checked_sub(1) else { return Some(Pulse::low(self.silence)) };
        let level = if step.is_multiple_of(2) { Level::High } else { Level::Low };
        if let Some(short) = self.short {
            return short.get(step as usize).map(|length| Pulse::new(level, *length));
        }
        let step = match (self.shape.lead, step) {
            (Some((mark, _)), 0) => return Some(Pulse::high(mark)),
            (Some((_, space)), 1) => return Some(Pulse::low(space)),
            (Some(_), _) => step - 2,
            (None, _) => step,
        };

        let (at, is_first) = (step / 2, step.is_multiple_of(2));
        if at >= self.code.count {
            return match self.shape.bits {
                Bits::Spaces { mark, .. } if at == self.code.count && is_first => Some(Pulse::high(mark)),
                _ => None,
            };
        }
        let is_one = self.code.bit(at);
        let length = match self.shape.bits {
            Bits::Spaces { mark, .. } if is_first => mark,
            Bits::Marks { space, .. } if !is_first => space,
            Bits::Spaces { zero, one, .. } | Bits::Marks { zero, one, .. } => {
                if is_one {
                    one
                } else {
                    zero
                }
            }
            Bits::Halves { half, one_starts, wide } => {
                let level = if is_first == is_one { one_starts } else { !one_starts };
                return Some(Pulse::new(level, if wide == Some(at) { 2 * half } else { half }));
            }
        };
        Some(Pulse::new(level, length))
    }

    /// The next pulse, and the step after it.
    fn pulse(&self, from: u32) -> Option<(Pulse, u32)> {
        let mut step = from;
        let mut pulse = self.at(step)?;
        loop {
            step += 1;
            match self.at(step) {
                Some(more) if more.level() == pulse.level() => {
                    pulse = Pulse::new(pulse.level(), pulse.length() + more.length());
                }
                Some(_) => return Some((pulse, step)),
                // A code ends with its last mark. A space after it is part of the silence that follows.
                None => return (pulse.level() == Level::High).then_some((pulse, step)),
            }
        }
    }

    /// How long the code lasts, without the silence before it.
    fn length(&self) -> u32 {
        let mut step = 1;
        let next = || {
            let (pulse, next) = self.pulse(step)?;
            step = next;
            Some(pulse.length())
        };
        core::iter::from_fn(next).sum()
    }

    fn silence_of(&self, gap: Gap) -> u32 {
        match gap {
            Gap::Lasts(length) => length,
            Gap::Fills(period) => period.saturating_sub(self.length()),
        }
    }
}

impl Iterator for Encoder {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let (pulse, step) = self.pulse(self.step)?;
        self.step = step;
        Some(pulse)
    }
}

impl signal::Encoder for Encoder {
    fn again(&mut self) {
        self.silence = match self.shape.held {
            Held::Whole(gap) => self.silence_of(gap),
            Held::Short { first, then, .. } => self.silence_of(if self.short.is_none() { first } else { then }),
        };
        if let Held::Short { pulses, .. } = self.shape.held {
            self.short = Some(pulses);
        }
        self.step = 0;
    }
}
