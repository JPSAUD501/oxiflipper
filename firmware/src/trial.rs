// SPDX-License-Identifier: GPL-3.0-only

//! After an update the resident part only starts this firmware a few times without hearing that it works, and then waits
//! in the recovery. It is told in a word beside the clock, which stays there over a restart.

use embassy_time::{Duration, Instant};
use oxiflipper_rescue::Notes;

use crate::calendar;

/// How long a new firmware has to show pictures and hear keys before it counts as one that works.
const LASTS: Duration = Duration::from_secs(5);

/// The one that this firmware is on. It goes by what the person sees and by nothing else: a card that is missing or broken
/// is no fault of the firmware, and must not send anybody to the recovery. The store is opened by the first turn of its
/// task, so one that cannot be read without a crash ends the firmware long before this.
#[derive(Default)]
pub enum Trial {
    /// Nobody saw anything yet.
    #[default]
    Dark,
    Shows {
        since: Instant,
    },
    Passed,
}

impl Trial {
    /// A picture is on the display.
    pub fn shows(&mut self, now: Instant) {
        if matches!(self, Self::Dark) {
            *self = Self::Shows { since: now };
        }
    }

    /// The interface had one more look at the keys.
    pub fn goes_on(&mut self, now: Instant) {
        if matches!(self, Self::Shows { since } if now > *since + LASTS) {
            *self = Self::Passed;
            // It does no harm where nobody asks.
            calendar::keep(Notes::WORD, Notes { starts: 0, works: true }.word());
        }
    }
}
