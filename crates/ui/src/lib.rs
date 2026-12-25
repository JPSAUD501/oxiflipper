// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of Oxiflipper: keys go in, pictures come out. Nothing here knows the hardware, so the firmware and the
//! simulator run the same code.

#![no_std]
#![forbid(unsafe_code)]

mod app;
mod fingers;
mod guards;
mod language;
mod lock;
mod shell;
mod system;

pub use app::{App, Change, End, Nature, Says};
pub use language::Language;
pub use lock::Code;
pub use shell::{Condition, Settings, Shell};
pub use system::System;
