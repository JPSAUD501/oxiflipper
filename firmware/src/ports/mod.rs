// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`, where the traits are, and
//! what a caller of each may count on.

pub mod battery;
pub mod clock;
pub mod contact;
pub mod ear;
pub mod emitter;
pub mod log;
pub mod pins;
pub mod power;
