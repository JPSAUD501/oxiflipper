// SPDX-License-Identifier: GPL-3.0-only

//! The ultrasonic sensor HC-SR04. It needs one pulse on a pin, and says on another how long a sound took to come back.
//! It lives from 5 V, and so does what it says: a pin of the Flipper that hears it has to stand that.

use crate::Pin;

/// Where Momentum's app has the pin that starts it.
pub const TRIGGER_PIN: Pin = Pin::Tx;
/// Where Momentum's app hears the echo.
pub const ECHO_PIN: Pin = Pin::Rx;
/// How long the pin that starts it is high, at least.
pub const TRIGGER_US: u32 = 10;
/// How long to wait for the end of the echo. A sensor that hears nothing gives up by itself long before, and one that is
/// not there never begins.
pub const LISTEN_MS: u32 = 250;
/// How long to wait before the next pulse, or the echo of the last one is heard again.
pub const REST_MS: u32 = 60;

/// An echo that is longer than this is none: the sensor hears up to 4 m, which is 23 ms, and it holds the pin for 38 ms
/// or more when nothing came back.
const LONGEST_ECHO_US: u32 = 30_000;

/// The air between the sensor and what it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// In degrees Celsius. One degree more or less is 2 mm in each meter.
    pub temperature: f32,
    /// In percent. It hardly counts.
    pub humidity: f32,
}

impl Default for Air {
    /// The air that Momentum's app always takes for given.
    fn default() -> Self {
        Self { temperature: 20.0, humidity: 50.0 }
    }
}

impl Air {
    /// In meters per second.
    pub fn speed_of_sound(self) -> f32 {
        331.3 + 0.606 * self.temperature + 0.0124 * self.humidity
    }
}

/// How far away something is, in meters, when the echo pin was high for so long. None when nothing came back.
pub fn distance(echo_us: u32, air: Air) -> Option<f32> {
    // The sound goes there and comes back.
    (echo_us <= LONGEST_ECHO_US).then(|| echo_us as f32 / 1e6 * air.speed_of_sound() / 2.0)
}
