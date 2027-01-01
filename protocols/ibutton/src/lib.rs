// SPDX-License-Identifier: GPL-3.0-only

//! Touch keys, which upstream calls iButton: read, emulated, written to a blank, and kept in `.ibtn` files.
//!
//! There are two sorts. The keys of Dallas talk over a wire that the [`Host`] pulls low, one [`Slot`] for each bit.
//! Cyfral and Metakom say the same thing again and again by themselves, so they are pulses: a [`Decoder`] hears them and
//! an [`Encoder`] says them.
//!
//! Nothing here waits or touches the wire. All times are in microseconds, and this is what a driver has to do in them:
//!
//! - **To talk to a key**, it carries out the slots of a [`Host`] and says what it saw. What has to be exact is a one,
//!   and the time from the fall to the look: 18 us, or 2 us at overdrive speed. A zero of 64 us may grow to 120 us, and
//!   one of 8 us at overdrive speed to 16 us. The wire may be high for longer than a slot asks, because a key waits for
//!   as long as it takes. So a timer does each slot, and the next one starts when somebody comes for it.
//! - **To be a key**, it asks a [`Slave`], which is an [`oxiflipper_edges::Key`], ahead of time what to do when the wire falls, and does that at once: a reader
//!   may look 15 us after the fall, or 2 us at overdrive speed. When the wire rises it says for how long it was low, and
//!   it has the next answer in place before the wire falls again, which may be 1 us later.
//!   A [`Chip`] is the same for a chip that somebody makes up.
//! - **To hear Cyfral and Metakom**, it gives the pulses of the comparator that also hears 125 kHz cards. **To be one of
//!   them**, it plays the pulses, and a high one lets go of the wire.
//!
//! What a key says comes from outside. It is numbers, or the bytes as they are, and never text.
//!
//! The lengths, the commands and the order in which blanks are tried are those of Momentum (`lib/ibutton` and
//! `lib/one_wire`). What the memory commands of a key do is from the datasheets of the DS1992, the DS1996 and the
//! DS2430A, which is the chip in a DS1971.

#![no_std]
#![forbid(unsafe_code)]

mod asking;
mod changes;
mod chip;
mod copying;
mod decoder;
mod encoder;
mod exchange;
mod file;
mod key;
mod picking;
mod reading;
mod rom;
mod search;
mod slave;
mod wire;
mod writing;

pub use oxiflipper_edges::{Hold, Slot};

pub use asking::{Asked, Asking};
pub use changes::Changes;
pub use chip::{Chip, Command, Told};
pub use copying::{Copied, Copying};
pub use decoder::Decoder;
pub use encoder::Encoder;
pub use exchange::Exchange;
pub use file::{KINDS, KeyReader};
pub use key::{Cyfral, Dallas, Image, Key, LARGEST, Memory, MemoryKind, Metakom, Model, Protocol};
pub use reading::{Found, Reading};
pub use rom::Rom;
pub use search::Search;
pub use slave::{Served, Slave};
pub use wire::{Act, Answer, Host, Job, Op, Speed, Step};
pub use writing::{Blank, Writing, Written};
