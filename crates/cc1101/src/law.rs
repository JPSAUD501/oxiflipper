// SPDX-License-Identifier: GPL-3.0-only

//! What a job asks of its radio, in the words of the chip. The device and the pretend one answer with the same code, so a
//! test on a computer hears the same no as a person does.

use oxiflipper_ports::{self as ports, Barred, Limits, Tuning, Untuned};

use crate::{
    Airtime, Band, Direct, Frequency, Packets, Place, Preset, Problem, Range, Refusal, Region, Rules, Station,
};

/// Where the device is, and how long it was on the air. The time is the one of the device, whichever radio sends.
#[derive(Clone, Copy)]
pub struct Law<'b> {
    pub region: Option<&'b Region>,
    pub airtime: &'b Airtime,
}

impl<'b> Law<'b> {
    pub fn rules(&self, limits: Limits) -> Rules<'b> {
        match limits {
            Limits::Region => Rules { range: Range::Usual, place: Place::of(self.region) },
            Limits::Beyond => Rules { range: Range::Usual, place: Place::Ignored },
            Limits::Wider => Rules { range: Range::Extended, place: Place::Ignored },
        }
    }

    /// As [`ports::Radio::may_send`].
    pub fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        let frequency = Frequency::new(hertz).ok_or(Barred::OutOfReach)?;
        self.airtime.allows(&self.rules(limits), frequency).map_err(barred)
    }

    /// As [`ports::Radio::region`].
    pub fn region(&self) -> Option<ports::Region> {
        let region = self.region?;
        let mut bands = [None; ports::Region::BANDS];
        for (place, band) in bands.iter_mut().zip(region.bands()) {
            let Band { from, to, power, duty } = *band;
            *place = Some(ports::Band { from, to, power, duty });
        }
        Some(ports::Region { country: region.country, bands })
    }
}

pub const fn barred(refusal: Refusal) -> Barred {
    match refusal {
        Refusal::OutsideUsualRange => Barred::Usual,
        Refusal::UnknownPlace => Barred::NoRegion,
        Refusal::OutsideBands => Barred::Region,
        Refusal::TimeUp { minutes } => Barred::TimeUp { minutes },
    }
}

impl Station<Direct> {
    pub fn of(to: &Tuning<'_>) -> Result<Self, Untuned> {
        Self::read(to, Preset::<Direct>::read)
    }
}

impl Station<Packets> {
    pub fn of(to: &Tuning<'_>) -> Result<Self, Untuned> {
        Self::read(to, Preset::<Packets>::read)
    }
}

impl<M> Station<M> {
    fn read(to: &Tuning<'_>, read: fn(&[u8]) -> Result<Preset<M>, Problem>) -> Result<Self, Untuned> {
        let frequency = Frequency::new(to.hertz).ok_or(Untuned::OutOfReach)?;
        let preset = read(to.registers).map_err(|_| Untuned::BadRegisters)?;
        Ok(Self { preset, frequency, isolated: to.is_isolated })
    }
}
