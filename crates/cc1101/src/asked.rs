// SPDX-License-Identifier: GPL-3.0-only

//! What a job asks of its radio, in the words of the chip, and what the chip answers, in those of the job. The device and
//! the pretend one use the same code, so a test on a computer hears the same no as a person does.

use oxiflipper_ports::{self as ports, Barred, Meter, Tuning, Untuned};

use crate::{Band, Board, Direct, Frequency, Packets, Preset, Problem, Radio, Refusal, Region, Station, Strength};

impl From<Refusal> for Barred {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::OutsideUsualRange => Self::Usual,
            Refusal::UnknownPlace => Self::NoRegion,
            Refusal::OutsideBands => Self::Region,
            Refusal::TimeUp { minutes } => Self::TimeUp { minutes },
        }
    }
}

impl From<Region> for ports::Region {
    fn from(region: Region) -> Self {
        let mut bands = [None; Self::BANDS];
        for (place, band) in bands.iter_mut().zip(region.bands()) {
            let Band { from, to, power, duty } = *band;
            *place = Some(ports::Band { from, to, power, duty });
        }
        Self { country: region.country, bands }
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

impl Strength {
    /// As a job has it, in tenths of a dBm.
    pub const fn tenths(self) -> i16 {
        self.half_dbm() * 5
    }
}

impl<B: Board> Meter for Radio<'_, B> {
    fn strength(&mut self) -> Option<i16> {
        Self::strength(self).map(Strength::tenths)
    }
}
