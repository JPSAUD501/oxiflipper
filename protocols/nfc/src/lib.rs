// SPDX-License-Identifier: GPL-3.0-only

//! What every family of NFC cards stands on.
//!
//! Each family is a crate of its own beside this one, with its commands, its memory and its part of the file. A card
//! that nobody needs then costs nothing, and a family can leave the firmware for a module on the SD card without the
//! others noticing. What two families need is here.
//!
//! # A conversation
//!
//! Nothing here waits, and nothing knows what time it is. A [`Reader`] says what to send and until when to listen. A
//! [`Card`] says what to answer and when. Every time is counted from the end of the last frame, in [`Cycles`] of the
//! field. Between them and the families are two layers that take care of what goes wrong:
//!
//! | | A reader has | A card has |
//! | --- | --- | --- |
//! | Which card, and is it still there | [`Session`], with [`a::Choosing`] or [`b::Choosing`] | [`a::Chip`] or [`b::Chip`] |
//! | What a family says in frames | a [`Dialog`] | a [`Tag`] |
//! | Messages of any length | [`blocks::Asking`] | [`blocks::Answering`] |
//! | What a family says in messages | a [`blocks::Talk`] | a [`blocks::Application`] |
//!
//! A family of ISO15693, FeliCa or ST25TB brings a [`Choosing`] of its own, and has the session for free.
//!
//! What was read stays in the family's part, however the reading ends: [`Seen`] says which parts are there.
//!
//! # What the driver of the radio has to do
//!
//! All of this was read in Momentum and in ST's library, and none of it was tried on a device.
//!
//! - Turn the field off for a [`Step::Reset`], each time and for at least as long as it says. Every reader starts with
//!   one, because only that brings back a card that another reader talked to.
//! - Leave the field on for a [`Step::Wait`], so that the card stays chosen until somebody knows the next question.
//! - Start a [`Send`] right when the air was quiet for its `gap`, by a timer that starts with the end of the last frame.
//!   What does not get ready in time goes out late, and that is always fine for the card. A family that needs the same
//!   time before each question asks for a [`pause`](Question::pause) that is long enough to get ready.
//! - Tell the reader about [`Heard::Silence`] when no answer *started* until `within` was over. An answer that started
//!   is heard to its end, however long that takes. The chip notices a start late, by up to 500 cycles in Momentum, and
//!   the times here have that in them.
//! - Start the answer of a card `after` the end of the reader's frame. In type A, one that chooses a card may only be
//!   0.4 microseconds late, or cards that answer together do not lie on top of each other. This is work for a timer that
//!   starts when the reader's frame ends, and not for the executor. What does not get ready in time goes out at a later
//!   moment that the technology allows.
//! - Give frames without the parity when that is odd for each byte, and with it when it is not
//!   ([`Frame::from_stream`] does that). Give the checksum as it is. The one of the chip stays off.
//! - Let the software go on choosing the card until it says [`Reply::Sleep`]. A chosen card that a reader wakes without
//!   sending it to sleep first starts over in silence, and the next questions are for the [`Card`] too.
//! - Hold frames of [`LONGEST_FRAME`](frame::LONGEST_FRAME) bytes. The chip keeps 512, so one fits whole, with its parity
//!   too.
//! - Say at which bit cards collided ([`Receive::Collisions`]), and put a frame that starts in the middle of a byte
//!   where [`Receive::Collisions`] wants it.

#![no_std]
#![forbid(unsafe_code)]

pub mod a;
pub mod air;
pub mod apdu;
pub mod b;
pub mod blocks;
mod bytes;
mod checksum;
pub mod file;
pub mod frame;
mod prepared;
mod protocol;
mod radio;
mod scan;
mod seen;
mod session;
mod tag;
mod terms;
mod time;
mod weight;

pub use bytes::Bytes;
pub use checksum::Checksum;
pub use frame::Frame;
pub use prepared::{Blocks, Front, NoRoom, Prepared};
pub use protocol::Protocol;
pub use radio::{Card, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology, Trouble};
pub use scan::Scan;
pub use seen::Seen;
pub use session::{Ask, Choice, Choosing, Dialog, Question, Session, Told};
pub use tag::{Chosen, Hears, Reaction, Tag};
pub use terms::{Rate, Rates, Terms};
pub use time::Cycles;
pub use weight::{KnownTag, Weight};
