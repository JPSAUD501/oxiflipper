// SPDX-License-Identifier: GPL-3.0-only

//! The signals that an app makes while they go out.

use oxiflipper_kit::{Lasts, Making, Part, Refusal, signal::Pulse};

use super::{Act, Bench, Does, Tools};

/// One of them, on one part.
#[derive(Clone, Copy)]
pub(super) struct Made {
    making: Making,
    /// Until when what the app gave goes out, in microseconds since the app opened.
    until: u64,
}

impl Bench {
    /// The part that needs more of its signal by now, and how many pulses.
    pub(crate) fn hungry(&self, now: u32) -> Option<(Part, usize)> {
        let now = u64::from(now) * 1000;
        self.made.iter().find_map(|(part, made)| {
            let left = u32::try_from(made.until.saturating_sub(now)).unwrap_or(u32::MAX);
            Some((*part, made.making.room(left)?))
        })
    }

    pub(crate) fn is_making(&self) -> bool {
        !self.made.is_empty()
    }

    /// What the app gave for this part. It may have stopped meanwhile.
    pub(crate) fn feed(&mut self, part: Part, pulses: &[Pulse]) {
        let Some(made) = self.made.get_mut(&part) else { return };
        made.making.gave(pulses);
        made.until += pulses.iter().map(|pulse| u64::from(pulse.length())).sum::<u64>();
        self.pulses.extend(pulses);
        if pulses.is_empty() {
            let until = u32::try_from(made.until.div_ceil(1000)).unwrap_or(u32::MAX);
            self.made.remove(&part);
            if let Some(begun) = self.uses.get_mut(&part).and_then(|with| with.begun.as_mut()) {
                begun.until = Some(until);
            }
        }
    }
}

impl Tools<'_> {
    pub(super) fn make(&mut self, part: Part, lasts: Lasts, act: Act) -> Result<(), Refusal> {
        // How often is for the app to say, so all that is left of it here is whether the key ends it.
        let lasts = if lasts == Lasts::WhileHeld { lasts } else { Lasts::UntilStopped };
        self.begin(part, Does::Works, 0, lasts, act);
        self.bench.made.insert(part, Made { making: Making::new(), until: u64::from(self.now) * 1000 });
        Ok(())
    }
}
