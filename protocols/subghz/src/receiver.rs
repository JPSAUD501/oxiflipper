// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{self as signal, Level, Pulse};

use crate::protocols::Listeners;
use crate::{Code, Selection};

/// After a silence as long as this one, in microseconds, whoever listens calls `silence`. No code has a longer one
/// inside, and upstream has nothing like it.
pub const SILENCE: u32 = 150_000;

/// Hears all protocols at once, in what comes out of [`Debounce`](signal::Debounce) or of a recording.
#[derive(Clone, Debug)]
pub struct Receiver {
    selection: Selection,
    listeners: Listeners,
    level: Option<Level>,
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
