// SPDX-License-Identifier: GPL-3.0-only

//! What phones read on a tag: links, texts, contacts, networks and the rest, in the NFC Forum's NDEF.
//!
//! An [`Area`] is where a kind of card keeps its messages. It gives each [`Message`], that gives each [`Record`], and that
//! has a [`Meaning`]. Everything looks into the memory of the card, whoever has it, and copies nothing. A page that nobody
//! read cuts a record there, and the others still say what they say.
//!
//! A [`Writer`] puts a message together, and [`wrapped`] makes it what goes on a card.

#![no_std]
#![forbid(unsafe_code)]

mod area;
mod contact;
mod meaning;
mod record;
mod text;
mod writer;

pub use area::{AHEAD, Area, Message, wrap, wrapped};
pub use contact::{Contact, Field};
pub use meaning::{Bluetooth, LinkKind, Meaning, Security, Wifi};
pub use record::{Format, Payload, Record};
pub use text::Text;
pub use writer::Writer;

/// The bytes of a card in the order of its addresses. None is a byte that it does not have, or that is not known.
pub trait Memory {
    fn byte(&self, at: usize) -> Option<u8>;
}

impl Memory for &[u8] {
    fn byte(&self, at: usize) -> Option<u8> {
        self.get(at).copied()
    }
}

impl<F: Fn(usize) -> Option<u8>> Memory for F {
    fn byte(&self, at: usize) -> Option<u8> {
        self(at)
    }
}

/// Several bytes in a row.
fn bytes<const COUNT: usize>(memory: &dyn Memory, at: usize) -> Option<[u8; COUNT]> {
    let mut all = [0; COUNT];
    for (place, at) in all.iter_mut().zip(at..) {
        *place = memory.byte(at)?;
    }
    Some(all)
}
