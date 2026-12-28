// SPDX-License-Identifier: GPL-3.0-only

//! How each protocol of remotes below 1 GHz does it. [`Engine`] is all of them behind the port [`Codes`].
//!
//! What a code is, and the files that keep one, are values that know no protocol: they are in `oxiflipper-codes`, and here
//! too for whoever needs both. The behavior is that of Momentum, whose `lib/subghz` was read for it.

#![no_std]
#![forbid(unsafe_code)]

mod count;
mod engine;
mod keeloq;
mod protocols;
mod receiver;
mod sender;
mod trial;

pub use engine::Engine;
pub use oxiflipper_codes::*;
pub use trial::{TrialCounter, TrialSignal};
