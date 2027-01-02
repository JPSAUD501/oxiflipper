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
mod host;
mod package;
mod passage;
mod random;
mod rules;
mod secrets;
mod serve;
mod shelf;
mod shipped;
mod typed;
mod visit;
mod window;

use guest::errand;

pub use apart::apart;
pub use ask::{Drawer, Folder};
pub use bell::Bell;
pub use beside::{Beside, Door, Game, catch_up};
pub use cage::{Cage, Gets, Left, Placed};
pub use cover::{Access, REGIONS, Region};
pub use drivers::{Can, Drivers};
pub use fault::Fault;
pub use files::{Home, trouble};
pub use guest::{End, Guest, Now, Screen};
pub use host::{World, run};
pub use package::{Allowed, Checked, Head, Loading, Package, Refusal, Sizes, Source, load};
pub use passage::{Lent, Passage};
pub use random::Numbers;
pub use secrets::{Kept, Secret, Slots, Unmade, Vault, make_secret, own_key};
pub use serve::{YES_OR_NO, serve};
pub use shelf::{Asked, Counter, Counters, Done, Errand, Job, Keeper, Listing, Machine, Opening, Sorter, Table, Tally};
pub use shipped::{List, Listed, Shelf};
pub use typed::{Stage, TypeDesk, Types};
pub use visit::Visit;
pub use window::{Act, Comes, Window};
