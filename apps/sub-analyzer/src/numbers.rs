// SPDX-License-Identifier: GPL-3.0-only

//! What can be worked out from the numbers of a file. None of it needs a radio.

/// How far light goes in a second, in millimeters.
const LIGHT: u64 = 299_792_458_000;
/// What the radio takes while it sends and while it waits, in microamperes. Assumed by Momentum's app.
const SENDING: u64 = 30_000;
const WAITING: u64 = 1_000;

/// In millimeters.
pub fn wavelength(frequency: u32) -> u32 {
    (LIGHT / u64::from(frequency.max(1))) as u32
}

/// How much weaker a signal is after a meter of air, in tenths of a decibel. Each ten times as far it is 20 dB more.
pub fn loss(frequency: u32) -> i32 {
    // 20 log10(f) - 147.55, where 20 log10(2) is 6.020599913.
    let thousands = i64::from(log2(frequency)) * 6_020_599_913 / 65_536 / 100_000;
    ((thousands - 1_475_500) / 1_000) as i32
}

/// The logarithm for the base 2, in parts of 65536. Of 0 it is 0, as of 1.
fn log2(number: u32) -> u32 {
    let whole = number.max(1).ilog2();
    // From 1 to 2, with 30 bits behind the point.
    let mut rest = u64::from(number.max(1)) << 30 >> whole;
    let mut log = whole;
    for _ in 0..16 {
        rest = rest * rest >> 30;
        let is_over = rest >> 31;
        rest >>= is_over;
        log = log << 1 | is_over as u32;
    }
    log
}

/// How a code is sent.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Pace {
    /// The shortest pulse, in microseconds.
    pub pulse: Option<u32>,
    /// Bits in a second.
    pub baud: Option<u32>,
    pub bits: Option<u32>,
    pub repeats: Option<u32>,
    /// Between two times, in milliseconds.
    pub delay: Option<u32>,
}

/// How long it takes, in microseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sending {
    pub once: u64,
    pub all: Option<All>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct All {
    pub time: u64,
    pub rest: Option<Rest>,
}

/// For a code with a silence between two times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rest {
    /// How much of the time the radio is on, in percent.
    pub duty: u32,
    /// On average, in microamperes.
    pub current: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Nrz,
    Manchester,
    ThreePwm,
    FourPwm,
}

impl Pace {
    /// How many of the shortest pulses a bit has, in tenths.
    pub fn pulses_in_bit(&self) -> Option<u32> {
        let tenths = u64::from(self.pulse?) * u64::from(self.baud?) / 100_000;
        Some(tenths.min(u32::MAX.into()) as u32)
    }

    /// Nobody measures a pulse to the last microsecond, so 1.9 of them are two.
    pub fn encoding(&self) -> Option<Encoding> {
        match (self.pulses_in_bit()? + 1) / 10 {
            1 => Some(Encoding::Nrz),
            2 => Some(Encoding::Manchester),
            3 => Some(Encoding::ThreePwm),
            4 => Some(Encoding::FourPwm),
            _ => None,
        }
    }

    pub fn sending(&self) -> Option<Sending> {
        let bits = u64::from(self.bits?);
        let once = match (self.baud, self.pulse) {
            (Some(baud), _) => bits * 1_000_000 / u64::from(baud.max(1)),
            // Four pulses for a bit, as most remotes do.
            (None, pulse) => bits * u64::from(pulse?) * 4,
        };
        let repeats = u64::from(self.repeats.unwrap_or(1));
        let on = once.saturating_mul(repeats);
        let off = u64::from(self.delay.unwrap_or(0)) * 1_000 * repeats.saturating_sub(1);
        let time = on.saturating_add(off);
        let share = |of: u64| (u128::from(on) * u128::from(of) / u128::from(time.max(1))) as u64;
        let rest = (off > 0).then(|| Rest {
            duty: share(100) as u32,
            current: (WAITING + share(SENDING - WAITING)) as u32,
        });
        Some(Sending { once, all: (repeats > 1).then_some(All { time, rest }) })
    }
}

/// How much the bytes of a key look like chance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chance {
    pub different: usize,
    /// In hundredths of a bit for each byte.
    pub entropy: u32,
    /// What it would be if all bytes were different.
    pub most: u32,
    pub pattern: Option<Pattern>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pattern {
    Zeros,
    Ones,
    Same,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Randomness {
    Low,
    Medium,
    High,
}

impl Chance {
    /// None for no bytes.
    pub fn of(bytes: &[u8]) -> Option<Self> {
        let first = *bytes.first()?;
        let count = bytes.len() as u32;
        let (mut different, mut known) = (0, 0);
        for (at, byte) in bytes.iter().enumerate() {
            if !bytes[..at].contains(byte) {
                different += 1;
                let times = bytes.iter().filter(|other| *other == byte).count() as u32;
                known += u64::from(times) * u64::from(log2(times));
            }
        }
        let hundredths = |log: u64| (log * 100 / u64::from(count) >> 16) as u32;
        let most = u64::from(count) * u64::from(log2(count));
        let pattern = match (different, first) {
            (1, 0x00) => Some(Pattern::Zeros),
            (1, 0xFF) => Some(Pattern::Ones),
            (1, _) if count > 1 => Some(Pattern::Same),
            _ => None,
        };
        Some(Self { different, entropy: hundredths(most.saturating_sub(known)), most: hundredths(most), pattern })
    }

    /// Momentum's app says low under 2 of 8 bits and high from 6 on. A key is too short to ever have 8, so this is the
    /// same part of what it can have.
    pub fn randomness(&self) -> Randomness {
        if 4 * self.entropy < self.most || self.most == 0 {
            Randomness::Low
        } else if 4 * self.entropy < 3 * self.most {
            Randomness::Medium
        } else {
            Randomness::High
        }
    }
}
