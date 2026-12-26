// SPDX-License-Identifier: GPL-3.0-only

use core::f64::consts::PI;

use oxiflipper_keypad::{Base, sum, tidy};
use oxiflipper_kit::Both;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Base,
    Temperature,
    Length,
    Angle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Base(Base),
    Celsius,
    Fahrenheit,
    Kelvin,
    Kilometer,
    Meter,
    Centimeter,
    Mile,
    Foot,
    Inch,
    Degree,
    Radian,
}

/// There is nothing colder than this, in degrees Celsius.
const ABSOLUTE_ZERO: f64 = -273.15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BelowAbsoluteZero;

impl Kind {
    pub const ALL: [Self; 4] = [Self::Base, Self::Temperature, Self::Length, Self::Angle];

    /// From one to the other as this kind is chosen, and then the rest of them.
    pub const fn units(self) -> &'static [Unit] {
        match self {
            Self::Base => &[Unit::Base(Base::Decimal), Unit::Base(Base::Hexadecimal), Unit::Base(Base::Binary)],
            Self::Temperature => &[Unit::Celsius, Unit::Fahrenheit, Unit::Kelvin],
            Self::Length => &[Unit::Kilometer, Unit::Mile, Unit::Meter, Unit::Foot, Unit::Centimeter, Unit::Inch],
            Self::Angle => &[Unit::Degree, Unit::Radian],
        }
    }

    /// Whether there is less than nothing of it.
    pub const fn takes_minus(self) -> bool {
        matches!(self, Self::Temperature | Self::Angle)
    }

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Base => Both { english: "Base", portuguese: "Base" },
            Self::Temperature => Both { english: "Temp.", portuguese: "Temp." },
            Self::Length => Both { english: "Length", portuguese: "Distância" },
            Self::Angle => Both { english: "Angle", portuguese: "Ângulo" },
        }
    }
}

impl Unit {
    pub const fn kind(self) -> Kind {
        match self {
            Self::Base(_) => Kind::Base,
            Self::Celsius | Self::Fahrenheit | Self::Kelvin => Kind::Temperature,
            Self::Kilometer | Self::Meter | Self::Centimeter | Self::Mile | Self::Foot | Self::Inch => Kind::Length,
            Self::Degree | Self::Radian => Kind::Angle,
        }
    }

    /// For the file, and for nothing else.
    pub const fn short(self) -> &'static str {
        match self {
            Self::Base(base) => base.short(),
            Self::Celsius => "C",
            Self::Fahrenheit => "F",
            Self::Kelvin => "K",
            Self::Kilometer => "km",
            Self::Meter => "m",
            Self::Centimeter => "cm",
            Self::Mile => "mi",
            Self::Foot => "ft",
            Self::Inch => "in",
            Self::Degree => "deg",
            Self::Radian => "rad",
        }
    }

    pub fn find(short: &str) -> Option<Self> {
        Kind::ALL.into_iter().flat_map(Kind::units).copied().find(|unit| unit.short() == short)
    }

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Base(Base::Decimal) => Both { english: "Decimal", portuguese: "Decimal" },
            Self::Base(Base::Hexadecimal) => Both { english: "Hexadecimal", portuguese: "Hexadecimal" },
            Self::Base(Base::Binary) => Both { english: "Binary", portuguese: "Binário" },
            Self::Celsius => Both { english: "Celsius", portuguese: "Celsius" },
            Self::Fahrenheit => Both { english: "Fahrenheit", portuguese: "Fahrenheit" },
            Self::Kelvin => Both { english: "Kelvin", portuguese: "Kelvin" },
            Self::Kilometer => Both { english: "Kilometers", portuguese: "Quilômetros" },
            Self::Meter => Both { english: "Meters", portuguese: "Metros" },
            Self::Centimeter => Both { english: "Centimeters", portuguese: "Centímetros" },
            Self::Mile => Both { english: "Miles", portuguese: "Milhas" },
            Self::Foot => Both { english: "Feet", portuguese: "Pés" },
            Self::Inch => Both { english: "Inches", portuguese: "Polegadas" },
            Self::Degree => Both { english: "Degrees", portuguese: "Graus" },
            Self::Radian => Both { english: "Radians", portuguese: "Radianos" },
        }
    }

    /// The next one of its kind, or the one before it.
    pub fn step(self, is_next: bool) -> Self {
        let units = self.kind().units();
        let at = units.iter().position(|unit| *unit == self).unwrap_or(0);
        units[if is_next { at + 1 } else { at + units.len() - 1 } % units.len()]
    }

    /// How many of the smallest thing that all of its kind are made of. These are exact: a mile is 1609.344 meters by
    /// its definition.
    const fn size(self) -> f64 {
        match self {
            Self::Kilometer => 100_000.0,
            Self::Meter => 100.0,
            Self::Centimeter => 1.0,
            Self::Mile => 160_934.4,
            Self::Foot => 30.48,
            Self::Inch => 2.54,
            Self::Degree => PI / 180.0,
            Self::Radian | Self::Base(_) | Self::Celsius | Self::Fahrenheit | Self::Kelvin => 1.0,
        }
    }

    /// The same in another unit of its kind.
    pub fn convert(self, value: f64, to: Self) -> Result<f64, BelowAbsoluteZero> {
        let celsius = match self {
            Self::Celsius => value,
            Self::Fahrenheit => sum(value, -32.0) / 1.8,
            Self::Kelvin => sum(value, ABSOLUTE_ZERO),
            _ => return Ok(value * self.size() / to.size()),
        };
        if tidy(celsius) < ABSOLUTE_ZERO {
            return Err(BelowAbsoluteZero);
        }
        Ok(match to {
            Self::Fahrenheit => sum(celsius * 1.8, 32.0),
            Self::Kelvin => sum(celsius, -ABSOLUTE_ZERO),
            _ => celsius,
        })
    }
}
