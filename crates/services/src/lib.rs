// SPDX-License-Identifier: GPL-3.0-only

//! What keeps the device alive and safe while nobody looks: when to warn, when to stop charging, when an alarm rings, what
//! the light shows, and what is told after something went wrong. Time comes in as a value, and what to do comes out. The
//! drivers in `firmware` carry it out. Nothing here has words for a person: those belong to the screens.

#![no_std]
#![forbid(unsafe_code)]

pub mod alarm;
pub mod battery;
pub mod calendar;
pub mod colors;
pub mod glow;
pub mod kept;
pub mod log;
pub mod record;
pub mod supply;
mod text;

pub use text::Text;
