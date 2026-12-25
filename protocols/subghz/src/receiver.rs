// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{self as signal, Level, Pulse};

use crate::protocols::Listeners;
use crate::{Code, Selection};

/// After a silence as long as this one, in microseconds, whoever listens calls `silence`. No code has a longer one
/// inside, and upstream has nothing like it.
pub const SILENCE: u32 = 150_000;

/// Hears all protocols at once, in what comes out of [`Debounce`] or of a recording.
#[derive(Clone, Debug)]
pub struct Receiver {
    selection: Selection,
    listeners: Listeners,
    level: Option<Level>,
}

/// Joins what noise cut in pieces: a pulse that is too short to be sent on purpose belongs to the one before it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Debounce {
    held: Option<Pulse>,
}

impl Receiver {
    pub fn new(selection: Selection) -> Self {
        Self { selection, listeners: Listeners::default(), level: None }
    }

    /// Changes what it listens for, and goes on.
    pub fn select(&mut self, selection: Selection) {
        self.selection = selection;
    }
}

impl signal::Decoder for Receiver {
    type Found = Code;

    /// When one pulse ends the codes of more than one protocol, the first in the order of
    /// [`Protocol`](crate::Protocol) counts.
    fn feed(&mut self, pulse: Pulse) -> Option<Code> {
        if self.level.replace(pulse.level()) == Some(pulse.level()) {
            self.listeners.reset();
        }
        self.listeners.hear(self.selection, pulse)
    }

    /// Most codes are over with the silence after them. Upstream only hears those once something else ends the silence.
    fn silence(&mut self) -> Option<Code> {
        match self.level.take() {
            Some(Level::High) => self.listeners.hear(self.selection, Pulse::low(SILENCE)),
            _ => None,
        }
    }

    /// Some listeners still remember what they said last, so that the rest of a code that goes on is not a new one.
    fn reset(&mut self) {
        self.listeners.reset();
        self.level = None;
    }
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
