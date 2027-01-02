// SPDX-License-Identifier: GPL-3.0-only

//! What is said to the second core, which runs ST's closed Bluetooth, and what it says back.
//!
//! [`Host`] carries out what `protocols/bluetooth` and `protocols/hid` describe. Packets and the time go in, and packets
//! and [`News`] come out:
//!
//! ```text
//! host.next(now, packet)  ->  send it  ->  host.heard(event, now)  ->  tell others  ->  host.next(now, packet) ..
//! ```
//!
//! It knows no hardware and never waits: who has the memory that the two cores share brings the packets, and asks again at
//! [`Host::deadline`]. It sends one command at a time, as ST's core wants, and decides each time what is missing between
//! what the device should be and what it is. So a phone that leaves halfway, or somebody who changes their mind, is not a
//! case of its own.
//!
//! [`system`] has the commands of ST's core that are not Bluetooth. The ones that write, delete or choose its firmware, or
//! that write or lock a key, are not there on purpose, so nobody can send them.
//!
//! Around it is what one owner in the firmware needs to give the radio to one after the other: a [`Table`] of who wants
//! what, a [`Shelf`] with the pairings of each of the devices that others take the Flipper for, and of each app, a
//! [`Roster`] of who paired, and the beacon that was [left on](LeftOn). The order is always the same: end what there is,
//! [open](Shelf::open) the book of the next, and begin that.
//!
//! These are on purpose not as upstream has them:
//!
//! - A code comes from real random numbers and can be any of the million. No code reaches a log.
//! - A person who says no to a pairing ends the link. There, the pairing goes on behind the closed screen.
//! - A key of a link has 16 bytes. There, 8 are enough, which a computer can try out.
//! - A phone that does not say that it got a message is let go after 30 seconds. There, everything waits for it.
//! - A phone that sent more than there was room for is let go, because its session is broken.
//! - After a test of the radio, the power is again what it was.

#![no_std]
#![forbid(unsafe_code)]

mod code;
mod event;
mod host;
mod kept;
mod layout;
mod left_on;
mod packet;
mod pieces;
mod roles;
mod roster;
mod setup;
mod shelf;
mod stack;
mod test;
mod timers;

pub mod system;

pub use code::Code;
pub use event::{Device, Devices};
pub use host::{Host, LocalVersion, News, Why};
pub use layout::Layout;
pub use left_on::{LeftOn, OnCard};
pub use packet::Packet;
pub use pieces::{Head, Joined, Joiner};
pub use roles::{AppFolder, AppRole, AppUse, BeaconOf, Claim, Me, Table, Taken, Use, Wish};
pub use roster::{Known, Roster};
pub use setup::{About, Refusal, Role};
pub use shelf::{Book, Opened, START, Sheet, Shelf, Trouble, Whose, begin};
pub use stack::{Found, Kind, Memory, Stack, Unfit, Version};
pub use test::{Channel, Pattern, Speed, Test, Unsupported};
