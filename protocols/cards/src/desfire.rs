// SPDX-License-Identifier: GPL-3.0-only

//! Cards that are a MIFARE DESFire. Each says with [`APPLICATION`](opal::APPLICATION) and its files what a reader needs.
//!
//! Which system a card belongs to is known from its applications alone, also when all of its files need a key:
//! [`systems`](systems::systems) has the list.

pub mod clipper;
pub mod itso;
pub mod myki;
pub mod nol;
pub mod opal;
pub mod systems;

use oxiflipper_desfire::{Contents, Memory};

/// The number of an application, in the order in which it goes through the air.
pub type Id = [u8; 3];

/// A file that was read whole.
fn file<'a>(memory: &'a Memory<'_>, application: Id, id: u8) -> Option<&'a [u8]> {
    match memory.application(application)?.file(id)?.contents() {
        Contents::All(bytes) => Some(bytes),
        _ => None,
    }
}
