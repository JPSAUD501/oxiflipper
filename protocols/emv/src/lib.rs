// SPDX-License-Identifier: GPL-3.0-only

//! Bank cards: what one says to anybody who asks.
//!
//! [`Reading`] asks as a terminal does until the moment before a payment, and stops there. It never asks for the
//! cryptogram that a payment is (GENERATE AC), never sends a PIN, and writes nothing. To say where its files are, a card
//! wants to hear about a payment first (GET PROCESSING OPTIONS). It hears what Momentum tells it, and nobody else hears
//! of it. Many cards count that as one more use in their [transaction counter](Card::counter). Some also answer it with a
//! cryptogram, which is not kept.
//!
//! What is read is private. So nothing here says any of it when it is printed for debugging. The layers of
//! [`oxiflipper_nfc`] do not know what goes through them, so whoever has a [`Session`](oxiflipper_nfc::Session) with a
//! bank card in it never prints that.
//!
//! A card cannot be copied: what makes a payment right is a secret that no reading gives.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod file;
mod reading;
mod tags;

pub use card::{Application, Card, Date, MOST_APPLICATIONS, MOST_PAYMENTS, Name, Number, Payment, Time};
pub use file::{Key, Loading, Saved};
pub use reading::Reading;
