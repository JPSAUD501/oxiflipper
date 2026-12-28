// SPDX-License-Identifier: GPL-3.0-only

//! What each part of the Flipper around the chip is told, and what its answers mean. Nothing here waits or touches a
//! bus: `firmware` carries it out. Where the numbers come from is in docs/architecture/hardware.md.

#![no_std]
#![forbid(unsafe_code)]

pub mod charger;
pub mod engine;
pub mod gauge;
pub mod glass;
pub mod identity;
pub mod keys;
pub mod light;
pub mod panel;
