// SPDX-License-Identifier: GPL-3.0-only

//! What weather stations and tire sensors send below 1 GHz, and the files that keep it.
//!
//! - [`Receiver`] hears the 26 kinds of weather sensors at once and gives a [`Reading`], and [`TireReceiver`] gives a
//!   [`Tire`]. Both are fed like the receiver of remotes, with what comes out of `oxiflipper_subghz::Debounce`.
//! - [`Latest`] is the list of who was heard, with the last thing each sensor said.
//! - [`SavedReader`] reads the files of both kinds, and [`Saved::lines`] writes them.
//! - [`Wake`] is the field that makes a tire sensor talk while the car stands still.
//!
//! Nothing here knows a radio, a screen or a card, and nothing sends by itself. Temperatures, pressures and wind are
//! numbers that know their unit.
//!
//! The codes, their timings and their checks are those of Momentum's apps Weather Station and TPMS Reader, which the
//! `NOTICE` names. Where a fact comes from elsewhere, it says so. The only table is the one of the timings, with about
//! 2 KB for all sensors, so nothing here has to live on the card.

#![no_std]
#![forbid(unsafe_code)]

mod check;
mod file;
mod halves;
mod latest;
mod measure;
mod pairs;
mod reading;
mod receiver;
mod sensor;
mod shapes;
mod tire;

pub use file::{Heard, Saved, SavedReader};
pub use latest::{Added, Age, FromSensor, Latest, Seen};
pub use measure::{Battery, Pressure, Temperature, Wind};
pub use reading::{More, Reading};
pub use receiver::Receiver;
pub use sensor::Sensor;
pub use tire::{Tire, TireReceiver, TireSensor, Wake};
