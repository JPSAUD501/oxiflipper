// SPDX-License-Identifier: GPL-3.0-only

use core::mem::replace;

use crate::instruction::{self, Batch, ENTER, ENTERED, ERASE, answer};
use crate::{Level, Signature, Step};

/// So many clocks in a second are tried, one after the other. A chip takes no more than a quarter of its own clock, and
/// it can have one of a few kHz.
const CLOCKS: [u32; 10] = [1_000_000, 400_000, 250_000, 125_000, 60_000, 40_000, 20_000, 10_000, 5_000, 1_000];

/// How often the signature is asked in each of the two steps for it. A clock that is too fast gives another one now and
/// then.
const REPEATS: usize = 5;

/// In milliseconds. Most chips need less than 20, and the ATmega103 has 112 in the `avrdude.conf` of avrdude.
const ERASING: u16 = 120;

/// Holds a chip in RESET and finds the fastest clock at which it can be spoken to. Everything else starts with this.
///
/// It ends with nothing when no chip answers. Then the pins are free again.
#[derive(Clone, Debug)]
pub struct Enter {
    /// The level at which RESET stops the chip.
    active: Level,
    next: Entering,
    is_asked: bool,
    clock: usize,
    batch: Batch,
    signature: Option<Signature>,
    /// Whether the clock was already made slower, to be sure of it.
    is_sure: bool,
}

#[derive(Clone, Copy, Debug)]
enum Entering {
    Take,
    Discharge,
    Pulse,
    HoldPulse,
    Hold,
    Settle,
    Ask,
    Identify {
        is_again: bool,
    },
    /// Gives a chip that is spoken to too fast back.
    Free,
    Release,
    Over,
}

/// The chip that is held now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entered {
    pub signature: Signature,
    /// In a second.
    pub clock: u32,
}

/// Erases the flash, the lock bits and mostly the EEPROM. A fuse says whether that one is spared.
///
/// Only letting go of the chip ends it, so [`Enter`] has to come again before anything else.
#[derive(Clone, Debug)]
pub struct Erase {
    next: Erasing,
    is_asked: bool,
}

#[derive(Clone, Copy, Debug)]
enum Erasing {
    Tell,
    Rest,
    Free,
    Release,
    Over,
}

impl Default for Enter {
    fn default() -> Self {
        Self::new()
    }
}

impl Enter {
    pub const fn new() -> Self {
        Self::with_reset(Level::Low)
    }

    /// The AT89S are no AVR, and are stopped by a high level.
    pub(crate) const fn with_reset(active: Level) -> Self {
        Self {
            active,
            next: Entering::Take,
            is_asked: false,
            clock: 0,
            batch: Batch::new(),
            signature: None,
            is_sure: false,
        }
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Option<Entered>> {
        self.hear(heard);
        self.ask()
    }

    pub(crate) fn ask(&self) -> Step<'_, Option<Entered>> {
        let clock = CLOCKS[self.clock.min(CLOCKS.len() - 1)];
        match self.next {
            Entering::Take => Step::Take { reset: self.active, clock },
            Entering::Discharge => Step::Wait(20),
            Entering::Pulse | Entering::Free => Step::Reset(!self.active),
            Entering::HoldPulse => Step::Wait(1),
            Entering::Hold => Step::Reset(self.active),
            // Datasheets ask for 20 ms.
            Entering::Settle => Step::Wait(50),
            Entering::Ask | Entering::Identify { .. } => Step::Exchange(self.batch.bytes()),
            Entering::Release => Step::Release,
            Entering::Over => Step::Done(self.signature.map(|signature| Entered { signature, clock })),
        }
    }

    pub(crate) fn hear(&mut self, heard: &[u8]) {
        if !replace(&mut self.is_asked, true) {
            return;
        }
        self.next = match self.next {
            Entering::Take => Entering::Discharge,
            Entering::Discharge => Entering::Pulse,
            Entering::Pulse => Entering::HoldPulse,
            Entering::HoldPulse => Entering::Hold,
            Entering::Hold => Entering::Settle,
            Entering::Settle => {
                self.batch.fill([ENTER]);
                Entering::Ask
            }
            Entering::Ask if heard.get(2) != Some(&ENTERED) => self.slow_down(),
            Entering::Ask if self.is_sure => Entering::Over,
            Entering::Ask => {
                self.batch.fill((0..REPEATS).flat_map(|_| [0, 1, 2]).map(instruction::signature));
                Entering::Identify { is_again: false }
            }
            Entering::Identify { is_again } => {
                let mut heard = (0..REPEATS).map(|at| Signature([0, 1, 2].map(|byte| answer(heard, 3 * at + byte))));
                let first = if is_again { self.signature } else { heard.next() };
                self.signature = first;
                let is_same = heard.all(|signature| Some(signature) == first);
                match (is_same, is_again) {
                    (false, _) => self.slow_down(),
                    (true, false) => Entering::Identify { is_again: true },
                    // The first clock at which it works may be only just slow enough.
                    (true, true) if self.clock > 0 && self.clock + 1 < CLOCKS.len() => {
                        self.is_sure = true;
                        self.clock += 1;
                        Entering::Free
                    }
                    (true, true) => Entering::Over,
                }
            }
            Entering::Free => Entering::Release,
            Entering::Release if self.is_sure => Entering::Take,
            Entering::Release | Entering::Over => Entering::Over,
        };
    }

    fn slow_down(&mut self) -> Entering {
        self.signature = None;
        self.is_sure = false;
        self.clock += 1;
        if self.clock < CLOCKS.len() { Entering::Take } else { Entering::Free }
    }
}

impl Default for Erase {
    fn default() -> Self {
        Self::new()
    }
}

impl Erase {
    pub const fn new() -> Self {
        Self { next: Erasing::Tell, is_asked: false }
    }

    pub fn step(&mut self, _heard: &[u8]) -> Step<'_, ()> {
        if replace(&mut self.is_asked, true) {
            self.next = match self.next {
                Erasing::Tell => Erasing::Rest,
                Erasing::Rest => Erasing::Free,
                Erasing::Free => Erasing::Release,
                Erasing::Release | Erasing::Over => Erasing::Over,
            };
        }
        match self.next {
            Erasing::Tell => Step::Exchange(&ERASE),
            Erasing::Rest => Step::Wait(ERASING),
            Erasing::Free => Step::Reset(Level::High),
            Erasing::Release => Step::Release,
            Erasing::Over => Step::Done(()),
        }
    }
}
