// SPDX-License-Identifier: GPL-3.0-only

use core::iter;

use oxiflipper_signal::{Level, Pulse};

/// Makes samples of what a radio heard: each is as high as the part of its time in which the signal was. So a pulse that
/// is shorter than a sample is heard too, only weaker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pulses {
    /// How many samples there are in a second.
    rate: u32,
    /// How much there is of the sample that is not whole yet, and how much of that was high.
    filled: u32,
    high: u32,
}

/// All of a sample. A microsecond is as many of these parts as there are samples in a second, so nothing is lost.
const WHOLE: u32 = 1_000_000;

impl Pulses {
    pub const fn new(rate: u32) -> Self {
        Self { rate, filled: 0, high: 0 }
    }

    /// The samples that this one makes whole. Whoever does not take all of them leaves out the rest of the pulse.
    pub fn feed(&mut self, pulse: Pulse) -> impl Iterator<Item = i16> {
        let mut left = u64::from(pulse.length()) * u64::from(self.rate);
        iter::from_fn(move || {
            let needs = WHOLE - self.filled;
            let is_whole = left >= u64::from(needs);
            let part = if is_whole { needs } else { left as u32 };
            left -= u64::from(part);
            self.filled += part;
            if pulse.level() == Level::High {
                self.high += part;
            }
            if !is_whole {
                return None;
            }
            let height = u64::from(self.high) * u64::from(u16::MAX) / u64::from(WHOLE);
            (self.filled, self.high) = (0, 0);
            Some((height as i32 + i32::from(i16::MIN)) as i16)
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use super::*;

    #[test]
    fn samples_are_as_high_as_their_part_of_the_signal() {
        // A sample is 40 µs. The third is high for half of that and the fourth for a quarter, and the last pulse is cut.
        let mut pulses = Pulses::new(25_000);
        let signal = [Pulse::high(100), Pulse::low(50), Pulse::high(10), Pulse::low(1_000_000)];
        let mut samples = Vec::new();
        signal.iter().for_each(|pulse| samples.extend(pulses.feed(*pulse).take(3)));
        assert_eq!(samples, [i16::MAX, i16::MAX, -1, -16_385, i16::MIN, i16::MIN, i16::MIN]);
    }
}
