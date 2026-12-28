// SPDX-License-Identifier: GPL-3.0-only

use crate::Pulse;

/// Joins what noise cut in pieces: a pulse that is too short to be sent on purpose belongs to the one before it, and so
/// does one of the same level.
#[derive(Clone, Copy, Debug)]
pub struct Debounce {
    shortest: u32,
    held: Option<Pulse>,
}

/// Pulses where those of the same level in a row are one, as they are in the air.
#[derive(Clone, Copy, Debug)]
pub struct Joined<I> {
    pulses: I,
    debounce: Debounce,
}

impl Debounce {
    /// The shortest pulse that counts, in microseconds. With zero they all do, and only those of the same level join.
    pub const fn new(shortest: u32) -> Self {
        Self { shortest, held: None }
    }

    /// The pulse before this one, once it is sure to be over.
    pub fn feed(&mut self, pulse: Pulse) -> Option<Pulse> {
        match self.held {
            Some(held) if pulse.length() < self.shortest || pulse.level() == held.level() => {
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

/// 30 microseconds, from upstream (`subghz_worker.c`).
impl Default for Debounce {
    fn default() -> Self {
        Self::new(30)
    }
}

impl<I> Joined<I> {
    pub fn new(pulses: impl IntoIterator<IntoIter = I>) -> Self {
        Self { pulses: pulses.into_iter(), debounce: Debounce::new(0) }
    }
}

impl<I: Iterator<Item = Pulse>> Iterator for Joined<I> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let Self { pulses, debounce } = self;
        pulses.find_map(|pulse| debounce.feed(pulse)).or_else(|| debounce.silence())
    }
}
