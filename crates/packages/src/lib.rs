// SPDX-License-Identifier: GPL-3.0-only

//! The packages of a firmware that are on the card: finds them, reads what each says about itself, hands one to the
//! updater, and reads afterwards how it went. It is here because two areas do it, the one for updates and the one that
//! puts the parts back, and it is code that has to be there when the card has nothing else.
//!
//! Whether a package can be installed is for [`oxiflipper_update::check`] to say, and for the updater once more.

#![no_std]
#![forbid(unsafe_code)]

mod after;
mod card;
mod hand;
mod install;
mod last;
mod look;
mod package;
pub mod words;

pub use after::{told, untold};
pub use card::{OnCard, beside, is_file, kilobytes, path};
pub use hand::{Asker, Ports, Word, is_too_low, leave_word, restart};
pub use install::{Against, Agreed, Parts, RadioStack, Stayed, Weighed, Yes, hand_over, too_low, weigh};
pub use last::{Asked, Last, Outcome, last, put_back_for, screen_after};
pub use look::{NEWS, Walk, describe, described};
pub use package::{Package, Packages, Place, Radios, Version, called, version, version_of};

/// The one that is in use.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Beside the end of the last update: who asked for it, and from where. The updater does not know.
const ASKED: &str = "update/.asked";
