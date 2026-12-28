// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`, where the traits are, and
//! what a caller of each may count on.

pub mod antenna;
pub mod app_air;
pub mod app_bluetooth;
pub mod app_cable;
pub mod app_cards;
pub mod app_nfc;
pub mod app_secrets;
pub mod app_wires;
pub mod backlight;
pub mod battery;
pub mod beacons;
pub mod bench;
pub mod bridge;
pub mod built;
pub mod buzzer;
pub mod card_reader;
pub mod cipher;
pub mod clock;
pub mod codes;
pub mod coil;
pub mod contact;
pub mod curve;
pub mod device;
pub mod disk;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod given;
pub mod gps;
pub mod key_cable;
pub mod key_pins;
pub mod keyboard;
pub mod links;
pub mod log;
pub mod machine;
#[expect(dead_code, reason = "whoever starts the tasks does not run the commands yet")]
pub mod makers;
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
pub mod tester;
pub mod unpacking;
pub mod update;
pub mod updating;
pub mod wires;
