// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Decimal;
use oxiflipper_stays::Stays;

/// A sensor sends degrees Celsius or Fahrenheit, and a person reads either.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Temperature {
    /// Millionths of a degree Celsius, as files have it. A tenth of a degree Fahrenheit survives that.
    celsius: i32,
}

/// What a tire has more than the air around it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Pressure {
    pascals: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Wind {
    /// In millimeters per second.
    pub speed: u32,
    /// Where it comes from, in tenths of a degree from north over east. None if the sensor has no vane.
    pub direction: Option<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Battery {
    Fine,
    Low,
}

/// Millionths in one.
const ONE: i64 = 1_000_000;

impl Temperature {
    /// From tenths of a degree.
    pub const fn from_celsius(tenths: i16) -> Self {
        Self { celsius: tenths as i32 * (ONE as i32 / 10) }
    }

    /// From tenths of a degree.
    pub const fn from_fahrenheit(tenths: i16) -> Self {
        // Five ninths of the millionths, in 32 bits: 500,000 is 55,555 times 9, and 5 more.
        let over = tenths as i32 - 320;
        let rest = over * 5;
        let half = if rest < 0 { -4 } else { 4 };
        Self { celsius: over * 55_555 + (rest + half) / 9 }
    }

    /// In tenths of a degree, rounded.
    pub const fn celsius(self) -> i32 {
        rounded(self.celsius as i64, ONE / 10) as i32
    }

    /// In tenths of a degree, rounded.
    pub const fn fahrenheit(self) -> i32 {
        rounded(self.celsius as i64 * 18, ONE) as i32 + 320
    }

    /// In degrees Celsius.
    pub const fn decimal(self) -> Decimal {
        Decimal(self.celsius as i64)
    }

    pub(crate) const fn to_bits(self) -> u32 {
        self.celsius as u32
    }

    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self { celsius: bits as i32 }
    }

    /// None for what is colder than anything can be, which is how a file says that there is none.
    pub(crate) fn from_decimal(celsius: Decimal) -> Option<Self> {
        let celsius = i32::try_from(celsius.0).ok()?;
        (i64::from(celsius) > -273 * ONE).then_some(Self { celsius })
    }
}

impl Pressure {
    pub const fn from_pascals(pascals: u32) -> Self {
        Self { pascals }
    }

    pub const fn pascals(self) -> u32 {
        self.pascals
    }

    /// In tenths of a bar, rounded.
    pub const fn bar(self) -> u32 {
        rounded(self.pascals as i64, 10_000) as u32
    }

    /// In tenths of a pound per square inch, rounded. One pound is 6894.757 Pa.
    pub const fn psi(self) -> u32 {
        rounded(self.pascals as i64 * 10_000, 6_894_757) as u32
    }

    /// In bar.
    pub const fn decimal(self) -> Decimal {
        Decimal(self.pascals as i64 * 10)
    }
}

/// The nearest whole result of a division. A half goes away from zero.
const fn rounded(number: i64, by: i64) -> i64 {
    let half = if number < 0 { -by / 2 } else { by / 2 };
    (number + half) / by
}
