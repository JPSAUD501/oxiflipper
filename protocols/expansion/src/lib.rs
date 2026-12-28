// SPDX-License-Identifier: GPL-3.0-only

//! What a module on the header, such as the Video Game Module, and a Flipper say to each other over a serial port.
//!
//! Both sides are here: [`Host`] is the Flipper, and [`Module`] is what is put on it. Bytes and the time in milliseconds go
//! in, and what is to be done comes out. Neither knows hardware, so a test joins the two.
//!
//! A module calls by pulling its line down for a moment. The Flipper answers with a heartbeat at 9600 baud. The module asks
//! for a speed, and both change to it. Then it can switch the 5 V of the header, and open a session, which carries the same
//! messages as the cable and the radio, 64 bytes at a time. Each frame but a heartbeat is answered with a status. Who hears
//! nothing for a quarter of a second, or something wrong, starts again from the beginning.
//!
//! A frame is its kind, what it carries, and the exclusive or of all of that:
//!
//! ```text
//! 01                 heartbeat
//! 02 status          00 done, 01 failed, 02 no such speed
//! 03 four bytes      a speed in baud, the lowest byte first
//! 04 control         00 open a session, 01 close it, 02 5 V on, 03 5 V off
//! 05 length bytes    up to 64 bytes of the session
//! ```
//!
//! A driver does this whenever something came or it is time:
//!
//! ```text
//! host.feed(bytes, now)     ->  host.next(now)     ->  do it
//! host.heard()              ->  into the session   ->  host.took(length, now)
//! host.say(now, |room| ..)  <-  out of the session
//! ```
//!
//! The checksum of a frame finds one wrong bit, but not two in the same place of two bytes. Every module that there is has
//! it like this, so it stays.

#![no_std]
#![forbid(unsafe_code)]

mod frame;
mod host;
mod module;
mod port;
mod steps;
mod talk;

pub use frame::{Control, Data, Fault, Frame, MOST, Packet, Reader, Status};
pub use host::{End, Host, Order, PortUse, Power};
pub use module::{Busy, Lost, Module, ModuleOrder};
pub use port::Port;
pub use talk::{NoSession, Talk};

/// The speed at which every conversation starts, in baud.
pub const FIRST_SPEED: u32 = 9_600;

/// Who hears nothing for this long takes the other for gone, in milliseconds.
const SILENCE: u64 = 250;
