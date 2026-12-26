// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::rc::Rc;

use oxiflipper_ports::{self as ports, Barred, Limits, Region, Tuning, Untuned, Used};

use crate::{Clock, Ear, Emitter, air::Lane};

/// A radio under 1 GHz. It hears what its ear is given, wherever it is tuned to, and notes what it sends.
#[derive(Clone)]
pub struct Radio {
    pub ear: Ear,
    pub emitter: Emitter,
    loudness: Loudness,
    now: Rc<Now>,
}

#[derive(Default)]
struct Now {
    frequency: Cell<Option<u32>>,
    barred: Cell<Option<Barred>>,
    untuned: Cell<Option<Untuned>>,
}

#[derive(Clone)]
struct Loudness(Rc<Cell<i16>>);

impl Radio {
    /// In tenths of a dBm, when nobody sends.
    pub const NOISE: i16 = -1000;

    pub(crate) fn new(clock: Clock) -> Self {
        let lane = Lane::default();
        Self {
            ear: Ear::new(lane.clone()),
            emitter: Emitter::new(clock, lane, |_| true),
            loudness: Loudness(Rc::new(Cell::new(Self::NOISE))),
            now: Rc::default(),
        }
    }

    /// Where it was tuned to last, in hertz.
    pub fn frequency(&self) -> Option<u32> {
        self.now.frequency.get()
    }

    /// How loud it is from now on, in tenths of a dBm.
    pub fn set_strength(&self, strength: i16) {
        self.loudness.0.set(strength);
    }

    /// Why it may not send from now on.
    pub fn bar(&self, barred: Option<Barred>) {
        self.now.barred.set(barred);
    }

    /// What is wrong with it from now on.
    pub fn fail(&self, untuned: Option<Untuned>) {
        self.now.untuned.set(untuned);
    }
}

impl ports::Radio for Radio {
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        assert!(!self.ear.is_listening() && !self.emitter.is_sending(), "it is in use");
        assert!(!to.registers.is_empty(), "it does not know how to listen");
        self.now.untuned.get().map_or(Ok(()), Err)?;
        self.now.frequency.set(Some(to.hertz));
        Ok(if to.from == ports::Antenna::Outside { Used::Outside } else { Used::Inside })
    }

    fn may_send(&self, _: u32, _: Limits) -> Result<(), Barred> {
        self.now.barred.get().map_or(Ok(()), Err)
    }

    fn region(&self) -> Option<Region> {
        None
    }

    fn listen(&mut self) -> (&mut dyn ports::Ear, &mut dyn ports::Meter) {
        (&mut self.ear, &mut self.loudness)
    }

    fn emitter(&mut self) -> &mut dyn ports::Emitter {
        &mut self.emitter
    }
}

impl ports::Meter for Loudness {
    fn strength(&mut self) -> i16 {
        self.0.get()
    }
}
