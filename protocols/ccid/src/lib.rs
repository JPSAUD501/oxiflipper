// SPDX-License-Identifier: GPL-3.0-only

//! A reader of smart cards at the cable of a computer, with a card in it that is a program.
//!
//! It is written from USB's "Device Class: Smart Card, Integrated Circuit(s) Cards Interface Devices" 1.1, and from ISO
//! 7816-3 and 7816-4 for the card. [`Reader`] takes the packets that came and says what to do next. It knows no hardware
//! and never waits, so whoever has the cable does this:
//!
//! - Describe an interface of the class [`CLASS`] with [`Commands::descriptor`], and with an endpoint for each of
//!   [`FROM_COMPUTER`], [`TO_COMPUTER`] and [`NEWS`].
//! - Give each packet to [`Reader::hear`], also while the card is at work, and send what comes of it as
//!   [`Message::packets`] has it, with the empty packet at the end when there is one.
//! - Send [`Reader::news`] on its endpoint when there is any: after a card went in or out, and after each
//!   [`Reader::reset`].
//! - Call [`Reader::reset`] when the computer resets the device or sets it up, and when it wakes from sleep.
//! - Answer a request of the class to the interface with [`asked`], and [`ABORT`] with [`Reader::abort`]. Any other is
//!   refused.
//! - Send [`Reader::still_working`] about once a second while the card has a command, or the computer gives up on it.
//!
//! ```
//! use oxiflipper_ccid::{Atr, Commands, Reader, Status, Step};
//!
//! let (mut command, mut answer) = ([0; 261], [0; 256]);
//! let mut reader = Reader::new(Commands::Short, &mut command, &mut answer);
//! reader.insert();
//! # let mut sent = Vec::new();
//! # let mut send = |packet: &[u8]| sent.push(packet.to_vec());
//! # let turn_on = [0x62, 0, 0, 0, 0, 0, 7, 0, 0, 0];
//! # let ask = [0x6F, 5, 0, 0, 0, 0, 8, 0, 0, 0, 0x00, 0xCA, 0, 0, 0];
//! # for packet in [&turn_on[..], &ask] {
//! let message = match reader.hear(packet) {
//!     Step::Nothing => None,
//!     Step::Reset => reader.hello(Atr::SHORTEST),
//!     Step::Command => reader.answer(|command, reply| match command.instruction {
//!         0xCA => reply.push(b"hello").map_or(Status::BROKEN, |()| Status::DONE),
//!         _ => Status::NO_SUCH_COMMAND,
//!     }),
//!     Step::Answer(message) => Some(message),
//! };
//! for packet in message.iter().flat_map(|message| message.packets()) {
//!     send(&packet);
//! }
//! # }
//! # assert_eq!(sent, [&b"\x80\x02\0\0\0\0\x07\0\0\0\x3B\0"[..], b"\x80\x07\0\0\0\0\x08\0\0\0hello\x90\0"]);
//! ```
//!
//! [`Commands::Short`] describes itself as Momentum's does, but for the 5 V that Momentum meant to say. These are on
//! purpose not as there:
//!
//! - The computer hears of a card that goes in or out. There it has to ask.
//! - Every message gets an answer. There, one of an unknown kind stays in the buffer and the next ones go behind it, past
//!   its end, and one that asks for T=1 stops the device.
//! - A card that was turned off is off, and one that is not there is an error for whoever asks it something.
//! - An error of the card comes alone. There, it has the data of the answer before in front of it.
//! - A command with 255 bytes goes through, and one that wants "0" bytes back means 256.
//! - The parameters that the computer set are the ones that it hears, with their right length.
//! - A command can come in a chain (ISO 7816-4), and what is too much for one answer waits for GET RESPONSE. The card only
//!   meets whole commands.
//! - With [`Commands::Long`], commands and answers can have 64 kB, by T=0 and by T=1.

#![no_std]
#![forbid(unsafe_code)]

mod apdu;
mod atr;
mod descriptor;
mod message;
mod reader;

pub use apdu::{Command, Full, Reply, Status};
pub use atr::{Atr, AtrFault, Protocol, Protocols};
pub use descriptor::{ABORT, CLASS, Commands, DESCRIPTOR, FROM_COMPUTER, NEWS, NEWS_MS, PACKET, TO_COMPUTER, asked};
pub use message::{Message, Packet, Packets};
pub use reader::{Reader, Step};
