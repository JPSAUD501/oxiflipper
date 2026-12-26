// SPDX-License-Identifier: GPL-3.0-only

//! What travels between a Flipper and a computer, a phone or an agent.
//!
//! The messages are those that every Flipper has, and ours beside them. Nothing here acts on what they say.

#![no_std]
#![forbid(unsafe_code)]

pub mod bluetooth;
mod detail;
mod frame;
mod messages;
mod wire;

pub use detail::{Detail, KeptDetail};
pub use frame::{Envelope, Frame, Full, Inbox, LARGEST, Outbox};
pub use messages::*;
pub use wire::{Broken, Kept, Read, Value, Write, Writer, read};
