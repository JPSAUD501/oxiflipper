// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{self as signal, Level, Pulse};

use crate::protocols::Listeners;
use crate::{Code, SILENCE, Selection};

/// Hears all protocols at once, in what comes out of [`Debounce`](oxiflipper_codes::Debounce) or of a recording.
#[derive(Clone, Debug)]
pub(crate) struct Receiver {
    selection: Selection,
    listeners: Listeners,
    level: Option<Level>,
}

impl Receiver {
    pub fn new(selection: Selection) -> Self {
        Self { selection, listeners: Listeners::default(), level: None }
    }
}

impl signal::Decoder for Receiver {
    type Found = Code;

    fn feed(&mut self, pulse: Pulse) -> Option<Code> {
        if self.level.replace(pulse.level()) == Some(pulse.level()) {
            self.listeners.reset();
        }
        self.listeners.hear(self.selection, pulse)
    }

    fn silence(&mut self) -> Option<Code> {
        match self.level.take() {
            Some(Level::High) => self.listeners.hear(self.selection, Pulse::low(SILENCE)),
            _ => None,
        }
    }

    fn reset(&mut self) {
        self.listeners.reset();
        self.level = None;
    }
}
