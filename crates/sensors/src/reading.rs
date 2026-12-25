// SPDX-License-Identifier: GPL-3.0-only

/// What a sensor measured. What it cannot measure is None.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// In degrees Celsius.
    pub temperature: f32,
    /// How much water the air has, in percent of what it can hold.
    pub humidity: Option<f32>,
    /// In pascals.
    pub pressure: Option<f32>,
    /// In parts per million.
    pub co2: Option<f32>,
}

impl Reading {
    pub(crate) const fn temperature(celsius: f32) -> Self {
        Self { temperature: celsius, humidity: None, pressure: None, co2: None }
    }

    pub(crate) const fn with_humidity(celsius: f32, percent: f32) -> Self {
        Self { humidity: Some(percent), ..Self::temperature(celsius) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    pub const ALL: [Self; 2] = [Self::Celsius, Self::Fahrenheit];

    pub fn of_celsius(self, degrees: f32) -> f32 {
        match self {
            Self::Celsius => degrees,
            Self::Fahrenheit => fahrenheit(degrees),
        }
    }
}

pub(crate) fn fahrenheit(celsius: f32) -> f32 {
    celsius * 1.8 + 32.0
}

pub(crate) fn celsius(fahrenheit: f32) -> f32 {
    (fahrenheit - 32.0) / 1.8
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PressureUnit {
    #[default]
    MillimetersOfMercury,
    InchesOfMercury,
    Kilopascals,
    Hectopascals,
}

impl PressureUnit {
    pub const ALL: [Self; 4] =
        [Self::MillimetersOfMercury, Self::InchesOfMercury, Self::Kilopascals, Self::Hectopascals];

    pub fn of_pascals(self, pascals: f32) -> f32 {
        let one = match self {
            Self::MillimetersOfMercury => 133.322_39,
            Self::InchesOfMercury => 3_386.388_6,
            Self::Kilopascals => 1_000.0,
            Self::Hectopascals => 100.0,
        };
        pascals / one
    }
}
