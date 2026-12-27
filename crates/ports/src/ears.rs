// SPDX-License-Identifier: GPL-3.0-only

//! What is heard below 1 GHz and is no remote.
//!
//! [`Ears`] is the port. What it says and the files that keep it are values, and they are here as well, without the
//! receivers.

pub use oxiflipper_ears::{Ears, Said, Wanted};

pub mod pages {
    pub use oxiflipper_pocsag::{Call, Function, Heard, PageFile, PageReader, Saved, Speed};
}

pub mod weather {
    pub use oxiflipper_weather::{
        Battery, FromSensor, Heard, Pressure, Reading, Saved, SavedReader, Sensor, Temperature, Tire, TireSensor, Wind,
    };
}
