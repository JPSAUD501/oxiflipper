// SPDX-License-Identifier: GPL-3.0-only

//! Whole cards of 13.56 MHz for an app that wants them: it finds and reads them, keeps them in the files of the Flipper,
//! writes them and is them. All of it is in the package of the app, and the firmware only has the radio, which is
//! [`Nfc`](oxiflipper_kit::Nfc).
//!
//! Nothing here waits for a card. The app looks again when it is woken, so its keys always work.

#![no_std]
#![forbid(unsafe_code)]

mod act;
mod card;
mod dump;
mod file;
mod program;
mod read;
mod write;

pub use act::can_be;
pub use card::{CardId, NfcCard};
pub use dump::Dump;
pub use program::{Program, introduction};
pub use read::{Cards, Seen, families};
pub use write::{Written, can_write};

use act::Acts;
use oxiflipper_kit::{Files, News, Nfc, Refusal};

impl<const FAMILIES: u16> Cards<FAMILIES> {
    /// Reads a card from a file, with what was changed of it. There is nothing in the memory when the file does not work.
    pub fn load(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Refusal> {
        file::load::<FAMILIES>(files, name, &mut self.dump)
    }

    /// Puts the card in a file, in the place of the one with this name. What was changed of that one goes with it.
    pub fn save(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Refusal> {
        file::save::<FAMILIES>(files, name, &mut self.dump)
    }

    /// Writes what is in the memory to the card that is there now, after [`Nfc::be_reader`]. `tell` hears how far it is.
    pub fn write(&mut self, nfc: &mut dyn Nfc, tell: &mut dyn FnMut(u8)) -> Result<Written, Refusal> {
        write::write::<FAMILIES>(nfc, &mut self.dump, tell)
    }

    /// The device is what is in the memory. It begins as [`Nfc::be`] does.
    pub fn act(&mut self, nfc: &mut dyn Nfc) -> Result<(), Refusal> {
        let acts = self.acts.insert(Acts::of::<FAMILIES>(&self.dump));
        acts.begin::<FAMILIES>(nfc, &mut self.dump)
    }

    /// Takes what the app hears while it is a card, all of it.
    pub fn news(&mut self, news: &News<'_>, nfc: &mut dyn Nfc) -> Result<(), Refusal> {
        match &mut self.acts {
            Some(acts) => acts.news::<FAMILIES>(news, nfc, &mut self.dump),
            None => Ok(()),
        }
    }
}
