// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device: to hear pulses, to read and keep files, to wait, to send, and
//! to be a key to log in.
//!
//! Each port has two sides. A driver writes a trait whose functions never wait: they answer, or say that they will wake
//! the one who asked. A job uses a small type with `async` calls over a reference to that trait, such as [`Files`] over
//! [`Card`]. So a job never names a driver, and there is one copy of each driver however many jobs use it, also those
//! that come from the SD card.
//!
//! Every wait can be dropped, because Back stops whatever goes on. What a job borrowed rests again when it drops it, and
//! nothing here has to be closed by hand.
//!
//! All sides of a port run on one executor, so nothing here is made for two threads.

#![no_std]
#![forbid(unsafe_code)]

mod asking;
mod beacon;
mod card;
mod clock;
mod ear;
mod emitter;
mod key_cable;
mod links;
pub mod machine;
pub mod mods;
mod person;
mod settings;
mod stop;
mod waker;

pub use asking::Asking;
pub use beacon::{Beacons, LastingYes, Silent};
pub use card::{Answer, Ask, Card, Desk, Files, Folder, Listed, Path, ROOM, Saving, Slot, serve};
pub use clock::Clock;
pub use ear::{Ear, Heard, Listening};
pub use emitter::{Emitter, Late, Permit, Sender, Unsent};
pub use key_cable::{KeyCable, NoComputer, Plugged, User};
pub use links::{Deed, DeedState, LinkTrouble, LinkWay, Links, PEER_NAME, Peer, PeerKind, Stack, StackVersion, Which};
pub use person::{Battery, Charge, Person, Random};
pub use settings::{Settings, Store, Stored, Unkept};
pub use stop::{Stop, Stopped};
pub use waker::WakerSlot;
