// SPDX-License-Identifier: GPL-3.0-only

//! A security key for the second step of a login (FIDO U2F, which newer programs call CTAP1).
//!
//! [`Hid`] turns what comes over the cable into messages, and [`Token`] answers them. Neither knows the hardware: the
//! card and the chip are [`Card`] and [`Chip`], which the firmware answers, and time comes in as a value.
//!
//! The files are upstream's, so a key that was registered there goes on working here and the other way round. These are
//! on purpose not as there:
//!
//! - A person agrees to one request of one site. There, a press counts for whatever comes next.
//! - A key file that cannot be read is trouble to show. There, a new key takes its place and every site is lost.
//! - The counter is saved before a signature leaves, and goes on from the date when its file is lost. There, it starts
//!   over from zero, and a site that looks at it locks the person out.
//! - Without a certificate on the card it still works, with one that is made for each key. Upstream's comes with the
//!   official firmware, and its private key opens only with what the factory put in the chip.

#![no_std]
#![forbid(unsafe_code)]

mod certificate;
mod doors;
mod hash;
mod hid;
mod message;
mod sites;
mod store;
mod token;

pub use certificate::{About, about};
pub use doors::{Card, Chip, ChipFault, Slot};
pub use hid::{Hid, LONGEST, Message, Packet, Packets, REPORT_MAP, Received};
pub use sites::{Known, Site};
pub use store::File;
pub use token::{
    Answer, Certificate, CertificateFault, News, Opened, PATIENCE, Purpose, Question, Reply, Start, Token, Trouble,
};
