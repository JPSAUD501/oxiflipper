// SPDX-License-Identifier: GPL-3.0-only

/// Pulses that go on by themselves, as a timer with 16 bits takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulses {
    pub beat: Beat,
    /// How many beats are a tick.
    pub divider: u32,
    /// In ticks, from one pulse to the next.
    pub period: u32,
    /// For how many of them the pin is high. None of them, or all, is a pin that stands still.
    pub high: u32,
}

/// For which part of the time a pin is high.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duty(u32);

impl Duty {
    const WHOLE: u32 = 1_000_000;

    /// None for more than all of it.
    pub fn millionths(millionths: u32) -> Option<Self> {
        (millionths <= Self::WHOLE).then_some(Self(millionths))
    }

    pub fn percent(percent: u8) -> Option<Self> {
        Self::millionths(u32::from(percent) * (Self::WHOLE / 100))
    }

    fn of(self, period: u32) -> u32 {
        match self.0 {
            0 => 0,
            Self::WHOLE => period,
            part => {
                let whole = u64::from(Self::WHOLE);
                let high = (u64::from(period) * u64::from(part) + whole / 2) / whole;
                // Whoever asks for pulses gets some.
                (high as u32).clamp(1, period - 1)
            }
        }
    }
}

/// What the timer counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    /// The clock of the core, at 64 MHz.
    Core,
    /// The slow crystal, at 32,768 Hz.
    Crystal,
}

impl Beat {
    pub const fn hertz(self) -> u32 {
        match self {
            Self::Core => 64_000_000,
            Self::Crystal => 32_768,
        }
    }
}

const ROUND: u32 = 1 << 16;

impl Pulses {
    /// The most that a timer can do, in hertz: one tick high and one low. What comes out gets coarse long before that. At
    /// 4 MHz there are 16 ticks for the duty, and between 21.3 and 32 MHz there is nothing.
    pub const FASTEST: u32 = Beat::Core.hertz() / 2;

    /// For TIM1, on A7. It divides by any number.
    pub fn on_a7(hertz: u32, duty: Duty) -> Option<Self> {
        let ticks = Beat::Core.hertz().checked_div(hertz)?;
        Self::new(Beat::Core, ticks / ROUND + 1, hertz, duty)
    }

    /// For LPTIM2, on A4. It divides by powers of two up to 128. What is slower than that counts the crystal, so below 8 Hz
    /// it is off by up to one part in 9,000.
    pub fn on_a4(hertz: u32, duty: Duty) -> Option<Self> {
        let ticks = Beat::Core.hertz().checked_div(hertz)?;
        let divider = (ticks / ROUND + 1).next_power_of_two();
        if divider <= 128 {
            Self::new(Beat::Core, divider, hertz, duty)
        } else {
            Self::new(Beat::Crystal, 1, hertz, duty)
        }
    }

    fn new(beat: Beat, divider: u32, hertz: u32, duty: Duty) -> Option<Self> {
        if !(1..=Self::FASTEST).contains(&hertz) {
            return None;
        }
        let under = divider * hertz;
        let period = ((beat.hertz() + under / 2) / under).min(ROUND);
        Some(Self { beat, divider, period, high: duty.of(period) })
    }

    pub const fn stands_still(self) -> bool {
        self.high == 0 || self.high == self.period
    }

    /// What comes out, in thousandths of a hertz.
    pub const fn millihertz(self) -> u64 {
        self.beat.hertz() as u64 * 1_000 / (self.divider as u64 * self.period as u64)
    }
}
