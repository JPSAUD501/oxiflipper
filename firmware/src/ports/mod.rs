// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

pub mod backlight;
pub mod battery;
pub mod beacons;
pub mod built;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod card_reader;
pub mod cipher;
pub mod clock;
pub mod device;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod disk;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod key_chip;
pub mod keyboard;
pub mod links;
pub mod log;
pub mod machine;
pub mod near;
pub mod person;
pub mod random;
pub mod reader;
pub mod store;
