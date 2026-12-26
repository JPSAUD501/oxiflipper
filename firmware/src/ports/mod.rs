// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

#[expect(dead_code, reason = "no area that is open has work")]
pub mod backlight;
pub mod battery;
#[expect(dead_code, reason = "no area that is open has work")]
pub mod beacons;
pub mod cipher;
pub mod clock;
pub mod ear;
pub mod emitter;
pub mod files;
pub mod given;
pub mod links;
pub mod log;
#[expect(dead_code, reason = "no area that is open has work")]
pub mod machine;
#[expect(dead_code, reason = "no area that is open has work")]
pub mod near;
#[expect(dead_code, reason = "no area that is open has work")]
pub mod person;
pub mod random;
pub mod reader;
#[expect(dead_code, reason = "nobody keeps a passcode or the programs yet, and nobody erases")]
pub mod store;
