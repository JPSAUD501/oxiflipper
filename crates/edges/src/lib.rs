// SPDX-License-Identifier: GPL-3.0-only

//! What stands between pulses and the registers of a timer, in both directions. The driver in `firmware/src/signals`
//! moves numbers, and everything that decides something about them is here:
//!
//! - [`Edges`] makes pulses of the times at which a pin rose and fell.
//! - [`Waves`], [`Bursts`] and [`Levels`] make of pulses what a timer has to be told, and [`Queue`] says how far it got.
//! - [`Left`] says how long that lasts, for whoever brings the next pulses.
//! - [`Row`] does it with pulses and bits that somebody gave as a whole, for any pin.
//! - [`Beat`] is a carrier in the steps that the timer has, and [`field`] judges the one of somebody else, once or for as
//!   long as it is there.
//! - [`Slot`] and [`Responder`] are the two sides of a 1-Wire bus.

#![no_std]
#![forbid(unsafe_code)]

mod beat;
mod bursts;
mod capture;
pub mod field;
mod left;
mod levels;
mod plan;
mod queue;
mod row;
mod waves;
mod wire;

pub use beat::Beat;
pub use bursts::Bursts;
pub use capture::{Edges, Heard, Inbox};
pub use left::Left;
pub use levels::Levels;
pub use plan::{Entry, Plan};
pub use queue::{Progress, Queue};
pub use row::{Is, Row};
pub use waves::{Tick, Waves, Width, low_and_high};
pub use wire::{Action, Contact, Course, Hold, Key, Responder, Slot};

/// How fast the core and both timers count.
pub const CLOCK: u32 = 64_000_000;
/// The same in a microsecond.
pub const PER_MICRO: u32 = CLOCK / 1_000_000;
