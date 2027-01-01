// SPDX-License-Identifier: GPL-3.0-only

//! What an app may do by Bluetooth, and what it hears of it. [`AppBluetooth`] is the
//! [`Bluetooth`](oxiflipper_kit::Bluetooth) of the app that is open, over whoever has the [`Radio`].
//!
//! - It stands before the radio. The right, the lock and the key count first, as in `crates/stage`, and nothing that the
//!   app may not do gets any further.
//! - No call waits, so an app keeps nobody waiting either. What is to go out waits here, and leaves while somebody
//!   [polls](AppBluetooth::poll_news).
//! - Only who the person paired is there for an app. It never sees a code, and never hears of a device that did not prove
//!   itself, so it cannot ask for something in the name of the firmware.
//! - When it is dropped, all that the app did is over.

#![no_std]
#![forbid(unsafe_code)]

mod guard;
mod port;
mod radio;
mod waiting;

pub use guard::{AppBluetooth, Who};
pub use radio::{Link, PIECE, Radio};
