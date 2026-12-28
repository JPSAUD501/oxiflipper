// SPDX-License-Identifier: GPL-3.0-only

//! Sends what a `.sub` file has, or a code that somebody made, once a person or a program asked for that. The screens of
//! Sub-GHz and a script do it with the same code, so that both ask the region, find the keys of a maker on the card, and
//! have the counter of a remote in its file before it goes out.
//!
//! - `card` is where the files are, and how they are read and changed.
//! - `keys` is what the card has of the keys and tables of the makers.
//! - `send` is what goes on the air.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod keys;
mod send;

use oxiflipper_design::Text;
use oxiflipper_files as files;
use oxiflipper_ports::codes::Refused;
use oxiflipper_ports::{Barred, Untuned};
use oxiflipper_storage::Error;

pub use card::{ASSETS, AUTOSAVE, SIGNALS, place, read, update};
pub use keys::{KEYS, maker, owner, read_secrets, secret, table};
pub use send::{
    Ended, How, OnCard, Out, Sending, Tools, Turns, What, Which, can_count, has_mode, late, play, press, ready, send,
    send_told, ways_to_count, whole, with_seed,
};

/// Why it did not go out, or not to its end.
#[derive(Debug)]
pub enum Trouble {
    Card(Error),
    File {
        error: files::Error,
        /// That of the line, or empty.
        key: Text<24>,
    },
    Radio(Untuned),
    Barred(Barred),
    Refused(Refused),
    /// Nobody who may send asked for it.
    Unasked,
    /// The card was slower than the signal.
    Late,
    /// No remote of its kind can be so.
    Invalid,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

impl From<files::Error> for Trouble {
    fn from(error: files::Error) -> Self {
        Self::File { error, key: Text::default() }
    }
}

impl From<Untuned> for Trouble {
    fn from(untuned: Untuned) -> Self {
        Self::Radio(untuned)
    }
}

impl From<Barred> for Trouble {
    fn from(barred: Barred) -> Self {
        Self::Barred(barred)
    }
}

impl From<Refused> for Trouble {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}
