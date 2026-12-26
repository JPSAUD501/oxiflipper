// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device: to hear pulses, to read and keep files, to wait, and to send.
//!
//! Each port has two sides. A driver writes a trait whose functions never wait: they answer, or say that they will wake
//! the one who asked. A job uses a small type with `async` calls over a reference to that trait, such as [`Files`] over
//! [`Card`]. So a job never names a driver, and there is one copy of each driver however many jobs use it, also those
//! that come from the SD card.
//!
//! Every wait can be dropped, because Back stops whatever goes on. What a job borrowed rests again when it drops it, and
//! nothing here has to be closed by hand.
//!
//! All sides of a port run on one executor, so nothing here is made for two threads. The one thing that a driver takes out
//! of there is the card in [`Near::act`], and that asks for [`Send`].

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod cipher;
mod clock;
mod ear;
mod emitter;
pub mod log;
mod near;
mod person;
mod random;
mod settings;
mod stop;
mod waker;

pub use card::{Answer, Ask, Card, Desk, Files, Folder, Listed, Path, ROOM, Saving, Slot, refuse_late, serve};
pub use cipher::{Block, Cipher, Direction, How, KeyDesk, KeySlot, Keys, NoCipher, Question};
pub use clock::Clock;
pub use ear::{Ear, Heard, Listening};
pub use emitter::{Emitter, Late, Permit, Sender, Unsent};
pub use log::Log;
pub use near::{Field, Guise, Near, NearFault, Reach};
pub use person::{Battery, Charge, Person};
pub use random::{NoneLeft, Pool, Random};
pub use settings::{Settings, Store, Stored, Unkept};
pub use stop::{Stop, Stopped};
pub use waker::WakerSlot;
