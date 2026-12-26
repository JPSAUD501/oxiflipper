// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`, where the traits are and
//! what a caller of each may count on.

pub mod backlight;
pub mod battery;
pub mod beacons;
pub mod cipher;
pub mod clock;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod links;
pub mod log;
pub mod near;
pub mod person;
pub mod radio;
pub mod random;
pub mod reader;
pub mod store;
