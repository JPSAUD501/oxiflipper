// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

/// After a silence as long as this one, in microseconds, whoever listens calls `silence`. No code has a longer one
/// inside, and upstream has nothing like it.
pub const SILENCE: u32 = 150_000;

/// Joins what noise cut in pieces: a pulse that is too short to be sent on purpose belongs to the one before it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Debounce {
    held: Option<Pulse>,
}

impl Debounce {
    /// In microseconds, from upstream (`subghz_worker.c`).
    const SHORTEST: u32 = 30;

    /// The pulse before this one, once it is sure to be over.
    pub fn feed(&mut self, pulse: Pulse) -> Option<Pulse> {
        match self.held {
            Some(held) if pulse.length() < Self::SHORTEST || pulse.level() == held.level() => {
                self.held = Some(Pulse::new(held.level(), held.length().saturating_add(pulse.length())));
                None
            }
            _ => self.held.replace(pulse),
        }
    }

    /// The last pulse, when nothing comes after it.
    pub fn silence(&mut self) -> Option<Pulse> {
        self.held.take()
    }
}
