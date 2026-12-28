// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Encoder as _, Level, Pulse};

use crate::{Code, Debounce, Extra, Pace, Protocol, Refused, Secret, sender::Sender};

/// What a radio sends so that another one can count it: this key of Princeton, again and again.
///
/// The numbers are those of upstream's own test (`princeton_for_testing.c`), so one Flipper can count what the other sends,
/// whichever firmware each has.
#[derive(Clone, Copy, Debug)]
pub struct TrialSignal {
    code: Sender,
    /// In microseconds, after each group.
    pause: u32,
    count: u32,
    sent: u32,
}

impl TrialSignal {
    const PACE: Pace = Pace { pulse: 300, guard: Some(30) };
    /// Upstream wants 9, and counts them so that there are 5. With 9 even a usual key is on the air for more than a tenth of
    /// the time.
    const GROUP: u32 = 5;
    /// From here on the bands allow a hundredth of the time, and not a tenth.
    const STRICT_FROM: u32 = 700_000_000;

    /// So many times, with pauses for the sake of whoever else is on this frequency.
    pub fn packets(key: u32, count: u32, hertz: u32) -> Result<Self, Refused> {
        let pause = if hertz < Self::STRICT_FROM { 900_000 } else { 14_000_000 };
        Ok(Self { pause, count, ..Self::endless(key)? })
    }

    /// Without any pause, until nobody wants more.
    pub fn endless(key: u32) -> Result<Self, Refused> {
        let code = Code::new(Protocol::Princeton, 24, key.into()).ok_or(Refused::CannotBeSent)?;
        let code = Sender::new(&code.with(Extra::Pace(Self::PACE)), &Secret::None)?;
        Ok(Self { code, pause: 0, count: u32::MAX, sent: 0 })
    }

    /// How many went out whole, by the pulses that were asked for.
    pub const fn sent(&self) -> u32 {
        self.sent
    }
}

impl Iterator for TrialSignal {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        if self.sent == self.count {
            return None;
        }
        if let Some(pulse) = self.code.next() {
            return Some(pulse);
        }
        self.sent += 1;
        if self.sent == self.count {
            return None;
        }
        self.code.again();
        if self.pause > 0 && self.sent.is_multiple_of(Self::GROUP) {
            return Some(Pulse::low(self.pause));
        }
        self.code.next()
    }
}

/// Counts how often one key of a [`TrialSignal`] came whole. [`Receiver`](crate::Receiver) wants to hear a code twice before
/// it believes it, which is right for a person and wrong for a count.
#[derive(Clone, Copy, Debug)]
pub struct TrialCounter {
    key: u32,
    debounce: Debounce,
    bits: u32,
    /// How many bits there are, or none until a silence.
    length: Option<u8>,
    high: u32,
    count: u32,
}

impl TrialCounter {
    /// More than any pulse of a bit, and less than the silence between two codes, in microseconds.
    const SILENCE: u32 = 5_000;

    pub fn new(key: u32) -> Self {
        Self { key, debounce: Debounce::default(), bits: 0, length: None, high: 0, count: 0 }
    }

    pub const fn count(&self) -> u32 {
        self.count
    }

    pub fn feed(&mut self, pulse: Pulse) {
        if let Some(pulse) = self.debounce.feed(pulse) {
            self.hear(pulse);
        }
    }

    /// Nothing comes for a while.
    pub fn silence(&mut self) {
        if let Some(pulse) = self.debounce.silence() {
            self.hear(pulse);
        }
        self.hear(Pulse::low(Self::SILENCE));
    }

    fn hear(&mut self, pulse: Pulse) {
        let length = pulse.length();
        if pulse.level() == Level::High {
            self.high = length;
        } else if length >= Self::SILENCE {
            self.count += u32::from(self.length == Some(24) && self.bits == self.key);
            (self.bits, self.length) = (0, Some(0));
        } else {
            // A bit is four short pulses long, and either part can lose or gain some on the way.
            const BIT: u32 = 4 * TrialSignal::PACE.pulse;
            let is_bit = (self.high + length).abs_diff(BIT) < BIT / 4;
            self.length = self.length.filter(|length| is_bit && *length < 24).map(|length| length + 1);
            self.bits = self.bits << 1 | u32::from(self.high > length);
        }
    }
}
