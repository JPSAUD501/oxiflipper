// SPDX-License-Identifier: GPL-3.0-only

//! The other end of a Flipper, for a program on a computer: the types of the messages, the operations that an agent asks
//! for by name, and a [`Device`] that is found, paired and asked, and that goes on after a connection that was lost.
//!
//! ```no_run
//! use oxiflipper_client::{Device, Error, Keys, Wait, address};
//!
//! # fn main() -> Result<(), Error> {
//! let device = Device::new(address(None)?, Keys::of_this_person()?);
//! let status = device.run("status", serde_json::json!({}), &mut Wait::for_the_end())?;
//! println!("{}", status.into_json());
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

mod connection;
mod device;
mod display;
mod door;
mod errors;
mod files;
#[allow(clippy::large_enum_variant, reason = "a computer has the room, and the generator writes them")]
mod generated;
mod json;
mod keys;
mod long;
mod shell;
mod words;

pub use connection::Connection;
pub use device::{Device, Done, Events, Greeting, Wait};
pub use display::{Display, PICTURE};
pub use door::{Address, Found, Stream, address, find};
pub use errors::{Error, Problem};
pub use files::Save;
pub use generated::*;
pub use json::{Operation, Operations, Refused, computed, event, job, operations, request, result};
pub use keys::{Key, Keys};
pub use words::said;
