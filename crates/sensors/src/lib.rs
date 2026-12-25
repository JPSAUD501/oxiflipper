// SPDX-License-Identifier: GPL-3.0-only

//! The sensors that a person connects to the header: what to tell each chip and when, what its answer means, and the
//! list of them that is kept on the card.
//!
//! Nothing here touches a pin or waits. A [`Sensor`] says its next [`Step`], such as to write two bytes or to wait for
//! 80 ms. Whoever has the pins does it and gives back a [`Reply`], until there is a [`Reading`] or a [`Trouble`]:
//!
//! ```
//! use oxiflipper_sensors::{Kind, Next, Place, Reply, Sensor, Step, Wiring};
//!
//! let wiring = Wiring::new(Kind::Lm75, Place::I2c { address: 0x48 }).expect("an LM75 can be there");
//! let mut sensor = Sensor::new(wiring);
//! let mut next = sensor.measure(0);
//! let celsius = loop {
//!     next = match next {
//!         Next::Do(Step::I2c { read: 2, .. }) => sensor.reply(Reply::Bytes(&[0x19, 0x00])),
//!         Next::Do(_) => sensor.reply(Reply::DONE),
//!         Next::Reading(reading) => break reading.temperature,
//!         Next::Same | Next::Trouble(_) => panic!("this one works"),
//!     };
//! };
//! assert_eq!(celsius, 25.0);
//! ```
//!
//! The kinds, their commands and the files follow Unitemp, and the ultrasonic sensor follows HC-SR04, both apps that
//! Momentum ships. `NOTICE` names their authors. What we do in another way is said where it is done, and
//! `tests/unitemp.rs` lists every answer that is not the same. Waits and constants that are not from there are **assumed**:
//! they are what we know of the datasheet of the chip. Nothing of this was tried with a real sensor.

#![no_std]
#![forbid(unsafe_code)]

mod aosong;
mod bosch;
mod checksum;
mod comfort;
mod dallas;
mod distance;
mod kind;
mod list;
mod machine;
mod pins;
mod reading;
mod search;
mod sensirion;
mod sensor;
mod settings;
mod step;
mod thermocouple;
mod ti;

pub use comfort::{dew_point, heat_index};
pub use dallas::{Address, Model};
pub use distance::{Air, ECHO_PIN, LISTEN_MS, REST_MS, TRIGGER_PIN, TRIGGER_US, distance};
pub use kind::{Bus, Kind, Quantities};
pub use list::{Entry, Fault, LONGEST_LINE, Name, Offset, SENSORS_FILE, Unread, entries};
pub use pins::{I2C_CLOCK, I2C_DATA, Pin, Place, SPI_CLOCK, SPI_IN, Wiring, choices, is_room};
pub use reading::{PressureUnit, Reading, TemperatureUnit};
pub use search::{Look, Search};
pub use sensor::{Next, Sensor, ThermocoupleFault, Trouble};
pub use settings::{SETTINGS_FILE, Settings};
pub use step::{Bytes, MOST_PULSES, MOST_READ, MOST_WRITTEN, Reply, Step};
