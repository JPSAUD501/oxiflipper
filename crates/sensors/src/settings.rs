// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::{PressureUnit, TemperatureUnit};

/// Where Unitemp keeps its settings, on the card. An older version had the folder at `/ext/unitemp`.
pub const SETTINGS_FILE: &str = "/ext/apps_data/unitemp/settings.cfg";

/// What a person chose, as Unitemp has it. A setting that it does not know goes into another file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The light stays on while the app is open.
    pub is_light_kept: bool,
    pub temperature: TemperatureUnit,
    pub pressure: PressureUnit,
    pub is_heat_index_shown: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            is_light_kept: true,
            temperature: TemperatureUnit::default(),
            pressure: PressureUnit::default(),
            is_heat_index_shown: false,
        }
    }
}

impl Settings {
    /// Each line is a name and a number. What is not there, or cannot be, is as in a new file, and a name that is there
    /// twice counts the last time.
    pub fn read(text: &[u8]) -> Self {
        let mut settings = Self::default();
        let words = text.split(|&byte| byte == b'\n').filter_map(|line| core::str::from_utf8(line).ok());
        for (key, number) in words.filter_map(|line| line.trim().split_once(' ')) {
            let Ok(number) = number.trim().parse::<usize>() else { continue };
            match key {
                "INFINITY_BACKLIGHT" => settings.is_light_kept = number != 0,
                "TEMP_UNIT" => settings.temperature = TemperatureUnit::ALL.get(number).copied().unwrap_or_default(),
                "PRESSURE_UNIT" => settings.pressure = PressureUnit::ALL.get(number).copied().unwrap_or_default(),
                "HEAT_INDEX" => settings.is_heat_index_shown = number != 0,
                _ => {}
            }
        }
        settings
    }
}

/// The whole file.
impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "INFINITY_BACKLIGHT {}", u8::from(self.is_light_kept))?;
        writeln!(f, "TEMP_UNIT {}", self.temperature as u8)?;
        writeln!(f, "PRESSURE_UNIT {}", self.pressure as u8)?;
        writeln!(f, "HEAT_INDEX {}", u8::from(self.is_heat_index_shown))
    }
}
