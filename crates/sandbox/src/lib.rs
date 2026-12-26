// SPDX-License-Identifier: GPL-3.0-only

//! Runs an app that somebody else wrote, without trusting it: the file that has it, what the person allowed, which memory
//! it gets, and all that it says and asks for.
//!
//! What crosses is in `oxiflipper-calls`. The jump into the app and every way out of it are in `firmware`, behind [`Cage`],
//! so all that decides something is here, and runs on a computer. Why it is like this is in docs/architecture/sandbox.md.

#![no_std]
#![forbid(unsafe_code)]

mod cage;
mod cover;
mod fault;
mod files;
mod guest;
mod package;
mod secrets;

pub use cage::{Access, Cage, Left, Placed};
pub use cover::{REGIONS, Region, cover, grain};
pub use fault::Fault;
pub use files::{Files, Home, Piece, Pieces};
pub use guest::{End, Guest, Now, Screen};
pub use package::{Allowed, Checked, Head, Package, Refusal, Sizes, load};
pub use secrets::{Kept, Secret, Slots, Unmade, Vault, make_secret, own_key};
