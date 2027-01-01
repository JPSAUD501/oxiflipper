// SPDX-License-Identifier: GPL-3.0-only

//! What travels between a Flipper and a computer, a phone or an agent.
//!
//! The messages are those that every Flipper has, and ours beside them. Nothing here acts on what they say.

#![no_std]
#![forbid(unsafe_code)]

pub mod bluetooth;
mod detail;
mod frame;
mod knows;
mod messages;
mod said;
mod wire;

pub use detail::{Detail, KeptDetail};
pub use frame::{Envelope, Frame, Full, Inbox, LARGEST, Letter, Outbox};
pub use knows::{Everyone, Knows, Operations};
pub use messages::*;
pub use said::{Choice, Flat, Form, INSIDE, Places, Said, Shape, after, count, forms, is_same, part, place};
pub use wire::{Broken, Kept, Value, Write, Writer, Written, fields, key, value};

/// How long a program that the person stopped with Back can do no more than read, in milliseconds. It is what
/// `again_after_ms` of a `STOPPED_BY_PERSON` starts from, on every link and on the display.
///
/// What tries again by itself, with pauses of 1, 2 and 4 seconds, has given up by then, and the person had the time to see
/// who it was. Whoever tells an agent to go on needs about as long to type it, so they do not notice.
pub const REFUSED_FOR: u32 = 10_000;
