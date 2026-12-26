// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::RATES;

use crate::CLOCK;

/// How the timer goes around for samples. Each one is a pulse, or the same pulse a few times, and how wide it is says how
/// high the sample is. The pulses themselves come faster than anybody hears.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pace {
    /// In beats of the clock, from one pulse to the next.
    pub wave: u16,
    /// How many pulses each sample is.
    pub times: u8,
}

impl Pace {
    /// None is a rate that is not one of [`RATES`].
    pub const fn of(rate: u32) -> Option<Self> {
        /// Nobody hears this many in a second. With more of them there are fewer steps for how wide each one is.
        const UNHEARD: u32 = 24_000;
        if rate < *RATES.start() || rate > *RATES.end() {
            return None;
        }
        let times = UNHEARD.div_ceil(rate);
        let pulses = rate * times;
        Some(Self { wave: ((CLOCK + pulses / 2) / pulses) as u16, times: times as u8 })
    }

    /// How wide the pulse of a sample is, in beats. `half` is that of the middle, between the lowest and the highest: from
    /// 0, which is silence, to half a [`wave`](Self::wave).
    pub const fn width(sample: i16, half: u16) -> u16 {
        let height = (sample as i32 - i16::MIN as i32) as u32;
        ((half as u32 * height) >> 15) as u16
    }

    /// How long so many samples take, in microseconds and not less.
    pub const fn micros(self, samples: u32) -> u64 {
        let beats = samples as u64 * self.wave as u64 * self.times as u64;
        beats.div_ceil(CLOCK as u64 / 1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_rate_repeats_its_pulses_until_nobody_hears_them() {
        let pace = |wave, times| Some(Pace { wave, times });
        assert_eq!([Pace::of(44_100), Pace::of(8_000)], [pace(1451, 1), pace(2667, 3)]);
        assert_eq!([Pace::of(1_000), Pace::of(96_000)], [pace(2667, 24), pace(667, 1)]);
    }

    #[test]
    fn a_pulse_goes_from_nothing_to_all_of_the_wave() {
        assert_eq!([i16::MIN, 0, i16::MAX].map(|sample| Pace::width(sample, 725)), [0, 725, 1449]);
    }
}
