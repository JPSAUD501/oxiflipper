// SPDX-License-Identifier: GPL-3.0-only

//! What the device says about itself by Bluetooth, for whoever has the radio to carry it out: who it is, the services that
//! a phone finds in it, the signals that it sends to nobody in particular, and the file of the devices that it knows.
//!
//! Nothing here sends or waits. The numbers of the services are the ones that the phone apps look for, so they are
//! upstream's. The keyboard is in `protocols/hid`, and the tags that are looked for are in `protocols/findmy`.
//!
//! A phone that knows the device remembers its services by their place and not by their number. So they go to the radio in
//! upstream's order, each with as many places as [`Service::places`] says. For the phone apps that is [`information`],
//! [`battery`] and [`serial`]. For a computer it is [`battery`], [`information`] and the keyboard.
//!
//! These are on purpose not as upstream has them:
//!
//! - The phone also reads that the battery is almost empty. There, the device says that it cannot tell.
//! - A long branch gives up its end, so that the date is always whole. There, the date is cut, and the phone apps read it.
//! - A phone that sends more than there was room for gets an [`serial::Overrun`]. There, it is a line in the log, and the
//!   bytes are lost.
//! - The root keys of the pairings do not reach a log by mistake.

#![no_std]
#![forbid(unsafe_code)]

mod beacon;
mod gatt;
mod identity;
mod pairings;
mod profile;

pub mod battery;
pub mod information;
pub mod serial;

pub use beacon::{Beacon, Incomplete, LONGEST, Pace, Power, Structures, structures};
pub use gatt::{Characteristic, Properties, ReportReference, Security, Service, Size, Uuid};
pub use identity::{Address, AddressKind, Name};
pub use pairings::{Pairings, PairingsFault, RootKeys, SWITCH_LENGTH, read_switch, switch};
pub use profile::{FAST, FAST_SECONDS, INTERVAL, Pairing, Profile, SLOW};
