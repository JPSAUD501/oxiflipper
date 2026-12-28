// SPDX-License-Identifier: GPL-3.0-only

//! What this device may send. There is one [`Law`] for all that sends, on both radios, and it can change at any moment: a
//! card with the file of another country comes, or the person turns a switch. What is on the air then ends by the law that
//! it began with, and the next signal asks the new one.

use core::cell::Cell;

use oxiflipper_ports::{Barred, Limits};

use crate::{Airtime, Frequency, Place, Range, Refusal, Region, Rules};

pub struct Law {
    factory: Option<Region>,
    /// The one of the phone's app, which wins.
    file: Cell<Option<Region>>,
    switches: Cell<Switches>,
    airtime: Airtime,
}

/// What the person took into their own hands. Nothing else in this device goes beyond its region.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Switches {
    /// The bands of the region do not count: `ignore_default_tx_region`.
    pub beyond: bool,
    /// The usual ranges of the chip do not count: `use_ext_range_at_own_risk`.
    pub wider: bool,
}

/// It is not a file of a region, or not all of one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Damaged;

impl Law {
    /// The region is the one that the factory wrote, or `None` for a device that is sold everywhere, which sends nowhere
    /// until a file says where it is.
    pub const fn new(factory: Option<Region>, airtime: Airtime) -> Self {
        let switches = Switches { beyond: false, wider: false };
        Self { factory, file: Cell::new(None), switches: Cell::new(switches), airtime }
    }

    /// The one that counts now.
    pub fn region(&self) -> Option<Region> {
        self.file.get().or(self.factory)
    }

    /// Follows the file of the phone's app, or the factory when there is none. One that is damaged says nothing about where
    /// the device is, so the region stays.
    pub fn follow(&self, file: Option<&[u8]>) -> Result<(), Damaged> {
        self.file.set(file.map(|bytes| Region::read(bytes).ok_or(Damaged)).transpose()?);
        Ok(())
    }

    pub fn switch(&self, to: Switches) {
        self.switches.set(to);
    }

    pub fn airtime(&self) -> &Airtime {
        &self.airtime
    }

    /// Gives the rules of this moment. A job never gets further than the [`Switches`] let it, whatever it asks for.
    pub fn with<T>(&self, limits: Limits, ask: impl FnOnce(&Rules<'_>) -> T) -> T {
        let Switches { beyond, wider } = self.switches.get();
        let region = self.region();
        ask(&Rules {
            range: if wider && limits == Limits::Wider { Range::Extended } else { Range::Usual },
            place: if beyond && limits != Limits::Region { Place::Ignored } else { Place::of(region.as_ref()) },
        })
    }

    /// Whether a signal could start now. To send asks again.
    pub fn allows(&self, frequency: Frequency, limits: Limits) -> Result<(), Refusal> {
        self.with(limits, |rules| self.airtime.allows(rules, frequency))
    }

    /// As [`Radio::may_send`](oxiflipper_ports::Radio::may_send).
    pub fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        let frequency = Frequency::new(hertz).ok_or(Barred::OutOfReach)?;
        Ok(self.allows(frequency, limits)?)
    }
}
