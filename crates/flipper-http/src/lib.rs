// SPDX-License-Identifier: GPL-3.0-only

//! What a Wi-Fi board with FlipperHTTP and a Flipper say to each other over a serial port, for the apps that need the
//! internet. It knows no port and no screen: bytes and the time go in, and what to do and what happened come out.
//!
//! [`Board`] is the Flipper's side. An app does this whenever something came, it is time, or a person asked for something:
//!
//! ```text
//! board.ask(&Ask::Request(..), now)
//! while let Some(order) = board.next(now)              ->  send it
//! while let Some(news) = board.feed(&mut bytes, now)   ->  use it
//! while let Some(news) = board.tick(now)               ->  use it, once the bytes are in
//! board.wakes()                                        ->  when to come back, if nothing comes
//! ```
//!
//! The board begins with its presence: before each thing that is asked, a `[PING]` goes out, and what comes before its
//! `[PONG]` is of something older. So a board that is not there is told from a server that is slow, and a download that
//! was stopped does not end up in the next answer.
//!
//! What a server says is an [`Outside`]. It has a length that the board counts, passes through in pieces, and is only
//! whole when [`Done::Whole`] says so. [`Reader`] takes the few values out of it that an app wants. The board itself accepts
//! any certificate when the right one fails, does not say so, and encrypts no socket. So nothing that comes through it is
//! known to be from the server that was asked, and neither is where a password goes.
//!
//! [`files`] are the ones that Momentum's apps have, and [`pretend`] is a board for tests and pictures.
//!
//! # Where the facts come from
//!
//! **Read**, and nothing was tried on a board. One agent read the public source of the board, version 2.2.0, which has the
//! MIT license, the texts inside of the image of version 2.1.4, which Momentum ships for the ESP32-S2, and the apps, and
//! wrote down what they say to each other. This was written from that record, by another one, who opened none of them.
//! Two things are **Assumed**: that the board takes a command of more than 512 bytes, which no app sends, and that what a
//! BW16 answers ends as with the others.
//!
//! In 2.1.4 the empty line before the end of an answer may be missing, so both ways are taken. The price is that a body
//! that lost its last two bytes on the way is taken for whole.

#![no_std]
#![forbid(unsafe_code)]

mod ask;
mod board;
mod buffer;
pub mod files;
mod hold;
mod json;
mod news;
mod outside;
pub mod pretend;
mod reader;
mod word;

pub use ask::{Ask, Method, Refused, Request, Socket, Upload};
pub use board::{Board, Order, Stage};
pub use json::{Encoded, Json};
pub use news::{Answer, Done, Fault, News};
pub use outside::Outside;
pub use reader::{Found, Reader, Value};
pub use word::{Account, Network, Secret, Word};
