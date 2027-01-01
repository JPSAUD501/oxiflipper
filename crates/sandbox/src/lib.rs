// SPDX-License-Identifier: GPL-3.0-only

//! Runs an app that somebody else wrote, without trusting it: the file that has it, what the person allowed, which memory
//! it gets, and all that it says and asks for.
//!
//! What crosses is in `oxiflipper-calls`. The jump into the app and every way out of it are in `firmware`, behind [`Cage`],
//! so all that decides something is here, and runs on a computer. Why it is like this is in docs/architecture/sandbox.md.

#![no_std]
#![forbid(unsafe_code)]

mod apart;
mod ask;
mod bell;
mod beside;
mod cage;
mod cover;
mod drivers;
mod fault;
mod files;
mod guard;
mod guest;
mod hardware;
mod host;
mod package;
mod random;
mod rules;
mod secrets;
mod shelf;
mod shipped;
mod visit;

pub use apart::apart;
pub use ask::{Drawer, Folder};
pub use bell::Bell;
pub use beside::{Beside, Door, Game, catch_up};
pub use cage::{Access, Cage, Left, Placed};
pub use cover::{REGIONS, Region, cover, grain};
pub use drivers::{Can, Drivers, NoDrivers};
pub use fault::Fault;
pub use files::{Files, Home, Piece, Pieces, trouble};
pub use guest::{End, Guest, Now, Screen};
pub use host::{World, run};
pub use package::{Allowed, Checked, Head, Package, Refusal, Sizes, load};
pub use random::Numbers;
pub use secrets::{Kept, Secret, Slots, Unmade, Vault, make_secret, own_key};
pub use shelf::{Counter, Counters, Facts, Keeper, Machine, Opening, Sorter, Tally};
pub use shipped::{List, Listed, Shelf};
pub use visit::Visit;
