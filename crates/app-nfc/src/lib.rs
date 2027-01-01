// SPDX-License-Identifier: GPL-3.0-only

//! The radio of 13.56 MHz for an app from the SD card: single frames, as a reader or as a card, and who may have it when.
//! What a family of cards says is in the package of the app, and `oxiflipper-kit-nfc` has it for whoever wants it.
//!
//! Three sides meet at a [`Desk`], and none waits for more than its own:
//!
//! - The app has the [`Port`], through the sandbox, which knows its rights and its keys. So what it may not do never gets
//!   here, and the port only looks at the lock and whether somebody else has the radio.
//! - Whoever runs the app says that the person [left](Desk::leave) or [locked](Desk::lock) the device, and that somebody
//!   else [takes the radio](Desk::take_away). All of that counts at once. It also passes on the [news](Desk::news).
//! - Whoever has the radio lends it with [`Desk::work`], which does one thing at a time. Each change at the desk drops what
//!   it is in the middle of, and the field is off then.
//!
//! What a card says to a reader is worked out in an interrupt, so the news and the prepared answers have a lock. Everything
//! else is for one executor.

#![no_std]
#![forbid(unsafe_code)]

mod desk;
mod port;
mod shared;
mod work;

pub use desk::Desk;
pub use port::Port;
