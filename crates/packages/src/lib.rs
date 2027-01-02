// SPDX-License-Identifier: GPL-3.0-only

//! The packages of a firmware that are on the card: finds them, reads what each says about itself, hands one to the
//! updater, and reads afterwards how it went. It is here because two areas do it, the one for updates and the one that
//! puts the parts back, and it is code that has to be there when the card has nothing else.
//!
//! Whether a package can be installed is for [`oxiflipper_update::check`] to say, and for the updater once more.

#![no_std]
#![forbid(unsafe_code)]

mod after;
mod bare;
mod card;
mod hand;
mod install;
mod last;
mod look;
mod own;
mod package;
pub mod words;

pub use after::{Settings, told, untold};
pub use bare::{Said, Walk, find, leave, put_back, said, size};
pub use card::{OnCard, beside, is_file, kilobytes, path};
pub use hand::{Asker, Ports, Word, forget, is_too_low, restart};
pub use install::{Against, Agreed, Parts, Stayed, Weighed, Yes, hand_over, too_low, weigh};
pub use last::{Asked, Last, Outcome, known_speed, last, pictures};
pub use look::{describe, look_at, news_of};
pub use own::Own;
pub use oxiflipper_rescue::PackageReader;
pub use package::{Package, Packages, Place, RadioStack, Version, called, news_in, short, version, version_of};

/// The one that is in use.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
