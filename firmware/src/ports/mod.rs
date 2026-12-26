// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

#[expect(dead_code, reason = "nobody starts it yet")]
pub mod app_cable;
pub mod battery;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod card_reader;
pub mod cipher;
pub mod clock;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod disk;
pub mod files;
pub mod keyboard;
pub mod links;
pub mod log;
pub mod near;
pub mod random;
