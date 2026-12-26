// SPDX-License-Identifier: GPL-3.0-only

//! The remotes of air conditioners.
//!
//! An air conditioner does not say what it does, so its remote keeps that, and most codes have all of it. There is one
//! module for each maker, with a `Remote` that knows what its machine takes, gives the [`Code`] for each change, and is
//! kept in the file of Momentum's app, which [`Reader`] reads. A `None` in the place of a code means that the remote
//! sends nothing then, such as for another fan speed while the machine is off.
//!
//! A [`Code`] is played as it is, or becomes the lengths that `oxiflipper_infrared::Raw` takes. It goes out once for each
//! press, and never again while a key is held: some codes turn a thing on and off, so a second one would undo the first.
//!
//! The codes and the rules are those of Momentum's three apps, whose authors are in `NOTICE`. The tests also compare them
//! with what others heard from real remotes.

#![no_std]
#![forbid(unsafe_code)]

mod choice;
mod code;
mod degrees;
mod file;
pub mod hitachi;
pub mod midea;
pub mod mitsubishi;

pub use code::{Code, Playback};
pub use degrees::Degrees;
pub use file::Reader;
