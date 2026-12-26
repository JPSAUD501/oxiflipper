// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device, over the drivers. Each file is one port of `crates/ports`.

pub mod battery;
pub mod cipher;
pub mod clock;
pub mod files;
pub mod log;
pub mod machine;
pub mod near;
pub mod random;
pub mod store;
pub mod update;
