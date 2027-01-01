// SPDX-License-Identifier: GPL-3.0-only

//! The cards and readers of 13.56 MHz for an app from the SD card: all of it but the chip.
//!
//! Three sides meet at a [`Desk`], and none waits for more than its own:
//!
//! - The app has the [`Port`], through the sandbox, which knows its rights and its keys. So what it may not do never gets
//!   here, and the port only looks at the lock and whether somebody else has the radio.
//! - Whoever runs the app says that the person [left](Desk::leave) or [locked](Desk::lock) the device, and that somebody
//!   else [takes the radio](Desk::take_away). All of that counts at once. It also passes on the [news](Desk::news).
//! - The [`Worker`] has the radio and the files, and does one thing at a time. Each change at the desk drops what it is in
//!   the middle of, and the field is off then.
//!
//! What a card says to a reader is worked out in an interrupt, so the news and the prepared answers have a lock. Everything
//! else is for one executor.

#![no_std]
#![forbid(unsafe_code)]

mod act;
mod desk;
mod dump;
mod file;
mod port;
mod read;
mod shared;
mod talk;
mod worker;
mod write;

pub use desk::Desk;
pub use dump::Held;
pub use port::Port;
pub use shared::Room;
pub use worker::Worker;
