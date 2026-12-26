// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

pub mod backlight;
pub mod battery;
pub mod beacons;
pub mod cipher;
pub mod clock;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod gps;
pub mod links;
pub mod log;
pub mod modules;
pub mod near;
pub mod person;
pub mod pins;
pub mod power;
pub mod random;
pub mod reader;
pub mod serial_ear;
pub mod store;
pub mod wires;
