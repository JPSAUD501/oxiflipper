// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper that is found like a lost key. It sends what a tag of Apple, Samsung or Tile sends, and every phone of that
//! network that comes by says where it heard it.
//!
//! A [`Tag`] comes from a real one, whose [`Signal`] another app wrote down or a person types, or from a key made for it:
//! [`PublicKey`]. [`State`] is what is kept on the card, and it gives the [`Beacon`] to send. Making the keys takes the
//! curve P-224, which the chip has a unit for, so whoever has the chip does the sum and [`Pair`] does the rest.
//!
//! The files are upstream's, so a tag that was put in there is here too, and the other way round. These are on purpose
//! not as there:
//!
//! - With no tag there is nothing to send. There, the device sends a key of zeros that no network can find.
//! - An address that Apple's network knows goes out as a random one, as its two top bits say. There, it goes out as a
//!   public one.
//! - A time or a strength that the file has and nobody can choose counts as the usual. There, it stops the device.
//! - What another app wrote down says itself whose tag it is. There, the person has to know it first.
//! - Data whose parts do not add up is refused. There, it is sent as it is.
//! - Base64 that is not a key of 28 bytes says why. There, the size that is looked at was never set.
//! - A tag can have several keys, one after another, so that nobody can follow the one who carries it by a single one.
//! - The private key can stay out of the file, since the device does not need it.
//!
//! [`Beacon`]: oxiflipper_bluetooth::Beacon

#![no_std]
#![forbid(unsafe_code)]

mod base64;
mod key;
mod signal;
mod state;
mod tag;

pub use key::{Contents, KeyFault, KeyFileFault, LONGEST_KEY_NAME, Pair, PrivateKey, PublicKey};
pub use signal::{Signal, SignalFault};
pub use state::{Choice, FOLDER, LONGEST_PATH, Lines, PATH, Seconds, State, Strength};
pub use tag::{Battery, Network, Tag, TagFault};
