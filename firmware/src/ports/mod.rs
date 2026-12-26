// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

pub mod app_wires;
pub mod battery;
pub mod clock;
pub mod gps;
pub mod log;
pub mod modules;
pub mod pins;
pub mod power;
pub mod serial_ear;
pub mod wires;
