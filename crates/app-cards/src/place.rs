// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::LARGEST;
use oxiflipper_kit::{Lasts, WAVES, rfid::Waves};
use oxiflipper_signal::Pulse;

/// As much as the largest key has, which is also as much as the most waves take that an app gives at once.
pub type Memory = [u8; LARGEST];

const _: () = assert!(WAVES * Waves::SIZE <= LARGEST);

/// The memory that is for one thing at a time.
pub(crate) struct Place<'m> {
    pub memory: &'m mut Memory,
    /// How much of it is what the key has that the device was last.
    pub of_key: usize,
}

impl<'m> Place<'m> {
    pub const fn new(memory: &'m mut Memory) -> Self {
        Self { memory, of_key: 0 }
    }

    /// The waves in the first so many bytes, as often as it lasts.
    pub fn train(&self, count: usize, lasts: Lasts) -> Train<'_> {
        let left = match lasts {
            Lasts::Once => Some(0),
            Lasts::Times(times) => Some(times.saturating_sub(1)),
            Lasts::WhileHeld | Lasts::UntilStopped => None,
        };
        Train { all: self.memory[..count].as_chunks().0, at: 0, time: 0, low: None, held: None, left }
    }
}

/// Waves as the pulses that they are. Two of the same level are one pulse, also where the waves begin again.
#[derive(Clone)]
pub(crate) struct Train<'p> {
    all: &'p [[u8; Waves::SIZE]],
    at: usize,
    time: u16,
    /// The second half of the wave before, when it did not go out yet.
    low: Option<Pulse>,
    held: Option<Pulse>,
    /// How often they come after this time. None is without an end.
    left: Option<u16>,
}

impl Train<'_> {
    fn part(&mut self) -> Option<Pulse> {
        if let Some(low) = self.low.take() {
            return Some(low);
        }
        loop {
            let Some(bytes) = self.all.get(self.at) else {
                if let Some(left) = &mut self.left {
                    *left = left.checked_sub(1)?;
                }
                if self.all.is_empty() {
                    return None;
                }
                self.at = 0;
                continue;
            };
            let Waves { on, off, times } = Waves::from_bytes(*bytes);
            if self.time == times {
                (self.at, self.time) = (self.at + 1, 0);
                continue;
            }
            self.time += 1;
            self.low = Some(Pulse::low(off.into()));
            return Some(Pulse::high(on.into()));
        }
    }
}

impl Iterator for Train<'_> {
    type Item = Pulse;

    /// Without an end it has to have both levels, or it never answers.
    fn next(&mut self) -> Option<Pulse> {
        loop {
            let Some(new) = self.part() else { return self.held.take() };
            match self.held {
                _ if new.length() == 0 => {}
                None => self.held = Some(new),
                Some(held) if held.level() == new.level() => {
                    self.held = Some(Pulse::new(held.level(), held.length() + new.length()));
                }
                Some(held) => {
                    self.held = Some(new);
                    return Some(held);
                }
            }
        }
    }
}
