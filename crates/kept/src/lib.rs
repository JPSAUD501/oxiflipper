// SPDX-License-Identifier: GPL-3.0-only

//! What the device keeps on itself and not on the card: a few small values, each under its number, in pages of the flash.
//! It knows bytes, and not what a setting is.
//!
//! - [`Pages`] is the flash as it is read, which never waits, and [`Writer`] is the right to change it.
//! - [`Key`] is the number of a value and the most that it can have.
//! - [`Store`] finds, keeps and forgets them.
//! - [`Waiting`] has what is not written yet.
//!
//! **How it lies there.** The pages are a ring. A change is written behind the last one, and the newest value of a number
//! counts. One page is always free. When the others are full, what still counts of the oldest one is written there, and its
//! number goes there last. From then on it counts and the oldest does not, so that one is free. So a page is erased only once
//! in many changes, all of them wear out alike, and at every moment each value is whole. A value that does not fit in what a
//! page has left goes on in the next one.
//!
//! **A loss of power** leaves the value of before or the new one, and touches no other. The first piece of a part comes
//! last and has the sum of all of it, so what was cut does not count. When the cut was in that one piece, the new value
//! can be there at the next start and the one of before at a later one, because the flash itself does not hold it. So the
//! last one is written once more before anything relies on it. A [`Key::twice`] that is kept again at each start does not go
//! back at all.
//!
//! **A store begins** with the value that nobody can do without, and there is none before that, so nothing else can be
//! kept first. When it [begins again](Store::begin_again) it goes from all of the old values to the new ones in one step.
//!
//! **Another firmware.** A value has a version for how its bytes are meant, which this only gives back. One with a number
//! that nobody here asks for came from a later firmware, and stays.

#![no_std]
#![forbid(unsafe_code)]

mod key;
mod pages;
mod part;
mod store;
mod waiting;

pub use key::Key;
pub use oxiflipper_rescue::{NotWritten, PAGE, Piece, Torn};
pub use pages::{Pages, Writer};
pub use store::{First, Source, Store, Unkept, Unusable, Value};
pub use waiting::{Ticket, Waiting};
