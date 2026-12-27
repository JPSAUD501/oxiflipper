// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`, where the traits are, and
//! what a caller of each may count on.

pub mod app_air;
pub mod app_bluetooth;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod app_cable;
pub mod app_cards;
pub mod app_nfc;
pub mod app_secrets;
pub mod app_wires;
pub mod backlight;
pub mod battery;
pub mod beacons;
pub mod bridge;
pub mod built;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod card_reader;
pub mod cipher;
pub mod clock;
pub mod coil;
pub mod contact;
pub mod device;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod disk;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod gps;
pub mod key_chip;
pub mod keyboard;
pub mod links;
pub mod log;
pub mod machine;
pub mod mods;
pub mod modules;
pub mod near;
pub mod person;
pub mod pins;
pub mod power;
pub mod radio;
pub mod random;
pub mod reader;
pub mod serial_ear;
pub mod store;
pub mod unpacking;
pub mod wires;
