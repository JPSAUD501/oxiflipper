// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Pitch;

use crate::CLOCK;

/// One wave of a tone, as the closest that the timer can count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wave {
    /// How many beats of the clock each step takes, less one.
    pub prescaler: u16,
    /// How many steps there are, less one.
    pub last: u16,
}

impl Wave {
    /// None is a pitch that the timer cannot give: no pitch at all, or a wave of more than a minute.
    pub fn of(pitch: Pitch) -> Option<Self> {
        const STEPS: u64 = 1 << 16;
        let pitch = u64::from(pitch.0);
        let beats = (u64::from(CLOCK) * 100 + pitch / 2).checked_div(pitch)?.max(2);
        let prescaler = (beats - 1) / STEPS;
        let steps = (beats + prescaler / 2) / (prescaler + 1);
        Some(Self { prescaler: prescaler.try_into().ok()?, last: (steps - 1).try_into().ok()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_the_closest_that_the_timer_has() {
        let wave = |prescaler, last| Some(Wave { prescaler, last });
        assert_eq!(Wave::of(Pitch::hertz(440)), wave(2, 48_484));
        assert_eq!(Wave::of(Pitch(418_601)), wave(0, 15_288));
        // The most steps that there are.
        assert_eq!(Wave::of(Pitch(97_656)), wave(0, u16::MAX));
        assert_eq!([Wave::of(Pitch(0)), Wave::of(Pitch(1))], [None, None]);
    }
}
