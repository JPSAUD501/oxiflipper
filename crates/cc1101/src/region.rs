// SPDX-License-Identifier: GPL-3.0-only

//! The country whose bands the device follows. The factory wrote a number into each one, and the phone's app can give it
//! another country in a file, `/int/.region_data`, that always wins.

use oxiflipper_protocol::{Broken, Read, Value, read};

use crate::{Band, Place};

/// The most bands that a country has here. A file with more is taken for damaged.
const MOST: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// Two letters, or "00" for a device that nobody marked.
    pub country: [u8; 2],
    bands: [Band; MOST],
    count: usize,
}

const NO_BAND: Band = Band { from: 0, to: 0, power: 0, duty: 0 };

const fn band(from: u32, to: u32) -> Band {
    Band { from, to, power: 12, duty: 50 }
}

impl Region {
    /// A device without the factory's number. Upstream lets it send in any band.
    pub const UNMARKED: Self = Self::new(*b"00", [band(0, 1_000_000_000)]);
    pub const EUROPE: Self = Self::new(*b"EU", [band(433_050_000, 434_790_000), band(868_150_000, 868_550_000)]);
    pub const AMERICA: Self = Self::new(
        *b"US",
        [band(304_100_000, 321_950_000), band(433_050_000, 434_790_000), band(915_000_000, 928_000_000)],
    );
    pub const JAPAN: Self = Self::new(*b"JP", [band(312_000_000, 315_250_000), band(920_500_000, 923_500_000)]);

    /// No more bands than fit is known when it is compiled.
    pub const fn new<const COUNT: usize>(country: [u8; 2], given: [Band; COUNT]) -> Self {
        const { assert!(COUNT <= MOST) };
        let mut bands = [NO_BAND; MOST];
        let mut index = 0;
        while index < COUNT {
            bands[index] = given[index];
            index += 1;
        }
        Self { country, bands, count: COUNT }
    }

    /// From the bytes of the file. `None` when it is damaged, and then the factory's number counts.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut region = Self { country: [0; 2], bands: [NO_BAND; MOST], count: 0 };
        read(bytes, &mut region).ok()?;
        (region.country != [0; 2]).then_some(region)
    }

    pub fn bands(&self) -> &[Band] {
        &self.bands[..self.count]
    }
}

impl<'r> Place<'r> {
    /// A device that is sold everywhere has no region until the phone gives it one.
    pub fn of(region: Option<&'r Region>) -> Self {
        region.map_or(Self::Unknown, |region| Self::Bands(region.bands()))
    }
}

impl<'a> Read<'a> for Region {
    fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
        match number {
            1 => self.country = value.bytes(2)?.try_into().map_err(|_| Broken::Value)?,
            2 => {
                let Stated(band) = value.message()?;
                *self.bands.get_mut(self.count).ok_or(Broken::Value)? = band;
                self.count += 1;
            }
            _ => {}
        }
        Ok(())
    }
}

/// A band as the file has it.
struct Stated(Band);

impl Default for Stated {
    fn default() -> Self {
        Self(NO_BAND)
    }
}

impl<'a> Read<'a> for Stated {
    fn field(&mut self, number: u32, value: Value<'a>) -> Result<(), Broken> {
        let Self(band) = self;
        match number {
            1 => band.from = value.uint32()?,
            2 => band.to = value.uint32()?,
            3 => band.power = value.int32()?.clamp(0, u8::MAX.into()) as u8,
            4 => band.duty = value.uint32()?.min(100) as u8,
            _ => {}
        }
        Ok(())
    }
}
