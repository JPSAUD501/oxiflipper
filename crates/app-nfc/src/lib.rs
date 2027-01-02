// SPDX-License-Identifier: GPL-3.0-only

//! The radio of 13.56 MHz for an app from the SD card: single frames, as a reader or as a card, and who may have it when.
//! What a family of cards says is in the package of the app, and `oxiflipper-kit-nfc` has it for whoever wants it.
//!
//! Three sides meet at a [`Desk`], and none waits for more than its own:
//!
//! - The app, through the sandbox, which knows its rights and its keys. So what it may not do never gets here, and the desk
//!   only looks at the lock and whether somebody else has the radio.
//! - Whoever runs the app says that the person [left](Desk::leave) or [locked](Desk::lock) the device, and that somebody
//!   else [takes the radio](Desk::take_away). All of that counts at once.
//! - Whoever has the radio, as a [`Reads`] or as a [`Tag`]. Each does one thing at a time, and each change at the desk drops
//!   what it is in the middle of, and the field is off then.
//!
//! The two are never at work together, and share nothing but the desk. So a firmware may have the code of only the one that
//! the app [needs](Desk::poll_comes).
//!
//! What a card says to a reader is worked out in an interrupt, so the news and the prepared answers have a lock. Everything
//! else is for one executor.

#![no_std]
#![forbid(unsafe_code)]

mod desk;
mod read;
mod signs;
mod tag;

pub use desk::Desk;
pub use read::Reads;
pub use signs::Said;
pub use tag::Tag;
