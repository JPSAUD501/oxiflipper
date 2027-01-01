// SPDX-License-Identifier: GPL-3.0-only

//! What the device keeps on itself and not on the card: a few small values, each under its name, in pages of the flash.
//! It knows bytes, and not what a setting is.
//!
//! - [`Pages`] is the flash as it is read, which never waits, and [`Writer`] is the right to change it.
//! - [`Key`] is the name of a value and the most that it can have.
//! - [`Store`] finds, keeps and forgets them.
//! - [`Waiting`] has what is not written yet, and says when to write it.
//!
//! **How it lies there.** The pages are two halves, and only one of them counts. A change is written behind the last one
//! in that half, and the newest value of a name counts. When there is no more room, what still counts is written to the
//! other half, and its number goes there last. From then on that half counts. So a page is erased only once in many
//! changes, both halves wear out alike, and at every moment one half is whole.
//!
//! **A loss of power** leaves the value of before or the new one, and touches no other. The first piece of a value comes
//! last and has the sum of all of it, so what was cut does not count. When the cut was in that one piece, the new value
//! can be there at the next start and the one of before at a later one, because the flash itself does not hold it. A
//! [`Key::twice`] that is kept again at each start does not go back like that.
//!
//! **A store begins** with the value that nobody can do without, and there is none before that, so nothing else can be
//! kept first. When it [begins again](Store::begin_again) it goes from all of the old values to the new ones in one step.
//!
//! **Another firmware.** A value has a number for how its bytes are meant, which this only gives back. One with a name
//! that nobody here asks for came from a later firmware, and stays.

#![no_std]
#![forbid(unsafe_code)]

mod bytes;
mod key;
mod pages;
mod record;
mod store;
mod waiting;

pub use bytes::{Bytes, Changed};
pub use key::{Key, LONGEST_NAME};
pub use oxiflipper_rescue::{NotWritten, PAGE, Piece, Torn};
pub use pages::{Pages, Writer};
pub use store::{First, Store, Unkept, Unusable, Value};
pub use waiting::{Moment, Next, QUIET, Ticket, Waiting};
