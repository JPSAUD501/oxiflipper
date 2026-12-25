// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Carrier;

use crate::CLOCK;

/// A carrier in beats of the clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Beat {
    pub period: u16,
    /// Each wave begins with this much of nothing. It is where the timer goes around, so a burst starts and ends there.
    pub off: u16,
}

impl Beat {
    /// The nearest that there is, for 10 kHz to 1 MHz, which is what upstream takes. None is beyond that, or never on.
    pub fn new(carrier: Carrier) -> Option<Self> {
        const WHOLE: u32 = 1_000_000;
        let Carrier { frequency: frequency @ 10_000..=1_000_000, duty: duty @ 1..=WHOLE } = carrier else {
            return None;
        };
        let period = (CLOCK + frequency / 2) / frequency;
        // At most 6400 times a million, which is more than 32 bits hold.
        let on = (u64::from(period) * u64::from(duty) + u64::from(WHOLE / 2)) / u64::from(WHOLE);
        let on = (on as u32).max(1);
        Some(Self { period: period as u16, off: (period - on) as u16 })
    }
}
