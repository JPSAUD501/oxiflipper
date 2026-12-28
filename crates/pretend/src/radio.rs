// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use oxiflipper_ports::{self as ports, Antenna, Barred, Limits, Region, Tuning, Untuned, Used};

use crate::{Clock, Ear, Emitter, air::Lane, packets::Air};

/// A radio under 1 GHz. It hears what its ear is given, wherever it is tuned to, and notes what it sends.
#[derive(Clone)]
pub struct Radio {
    pub ear: Ear,
    pub emitter: Emitter,
    loudness: Loudness,
    now: Rc<Now>,
    pub(crate) air: Rc<RefCell<Air>>,
    pub(crate) clock: Clock,
}

/// How loud it is at a frequency, in tenths of a dBm.
type Remote = Box<dyn Fn(u32) -> i16>;

#[derive(Default)]
struct Now {
    frequency: Cell<Option<u32>>,
    barred: Cell<Option<Barred>>,
    region: Cell<Option<Region>>,
    untuned: Cell<Option<Untuned>>,
    /// Somebody who sends all the time, and how loud that is at each frequency.
    remote: RefCell<Option<Remote>>,
    has_module: Cell<bool>,
    is_outside: Cell<bool>,
}

#[derive(Clone)]
struct Loudness {
    strength: Rc<Cell<i16>>,
    now: Rc<Now>,
}

impl Radio {
    /// In tenths of a dBm, when nobody sends.
    pub const NOISE: i16 = -1000;

    pub(crate) fn new(clock: Clock) -> Self {
        let (now, lane) = (Rc::<Now>::default(), Lane::default());
        let loudness = Loudness { strength: Rc::new(Cell::new(Self::NOISE)), now: now.clone() };
        let (ear, emitter) = (Ear::new(lane.clone()), Emitter::new(clock.clone(), lane, |_| true));
        Self { ear, emitter, loudness, now, air: Rc::default(), clock }
    }

    /// Where it was tuned to last, in hertz.
    pub fn frequency(&self) -> Option<u32> {
        self.now.frequency.get()
    }

    /// Whether that was the radio outside.
    pub fn is_outside(&self) -> bool {
        self.now.is_outside.get()
    }

    /// How loud it is from now on, in tenths of a dBm.
    pub fn set_strength(&self, strength: i16) {
        self.loudness.strength.set(strength);
    }

    /// A remote that is held beside it. It says how loud that is where the radio is tuned to.
    pub fn hold(&self, remote: Option<Remote>) {
        *self.now.remote.borrow_mut() = remote;
    }

    /// Whether there is a radio outside from now on.
    pub fn set_module(&self, has_module: bool) {
        self.now.has_module.set(has_module);
    }

    /// Where it is from now on.
    pub fn set_region(&self, region: Option<Region>) {
        self.now.region.set(region);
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
        let is_outside = match to.from {
            Antenna::Automatic => self.now.has_module.get(),
            Antenna::Inside => false,
            Antenna::Outside if self.now.has_module.get() => true,
            Antenna::Outside => return Err(Untuned::NoModule),
        };
        self.now.is_outside.set(is_outside);
        self.now.frequency.set(Some(to.hertz));
        Ok(if is_outside { Used::Outside } else { Used::Inside })
    }

    fn may_send(&self, _: u32, _: Limits) -> Result<(), Barred> {
        self.now.barred.get().map_or(Ok(()), Err)
    }

    fn region(&self) -> Option<Region> {
        self.now.region.get()
    }

    fn listen(&mut self) -> (&mut dyn ports::Ear, &mut dyn ports::Meter) {
        (&mut self.ear, &mut self.loudness)
    }

    fn has_module(&mut self) -> bool {
        self.now.has_module.get()
    }

    fn emitter(&mut self) -> &mut dyn ports::Emitter {
        &mut self.emitter
    }
}

impl ports::Meter for Loudness {
    fn strength(&mut self) -> Option<i16> {
        let remote = self.now.remote.borrow();
        let held = remote.as_ref().zip(self.now.frequency.get()).map(|(remote, frequency)| remote(frequency));
        let is_there = !self.now.is_outside.get() || self.now.has_module.get();
        is_there.then(|| held.unwrap_or(self.strength.get()))
    }
}
