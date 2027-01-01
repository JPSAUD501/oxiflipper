// SPDX-License-Identifier: GPL-3.0-only

//! What an app may do at the cable of a computer, and what it hears of it.
//!
//! [`AppCable`] is the [`Usb`](oxiflipper_kit::Usb) of the app that is open, over whoever has the [`Cable`]. [`Typing`]
//! types a text for it, by the cable or by air. [`AppTerminal`] is its command in the terminal, [`AppSession`] the remote
//! control that it carries, and [`AppLeader`] the program that opened it and leads it. [`AppComputer`] has all four, and its
//! [`Port`] answers a guest of the sandbox.
//!
//! - Whether the app may do it is decided before, by the [sandbox](oxiflipper_sandbox). Only for a text to type is it
//!   decided here, because an app asks that of the person and not of a driver.
//! - No call waits, so an app keeps nobody waiting either. What is to go out waits at a [`Desk`](oxiflipper_usb::Desk), and
//!   a computer that brings more than the app takes has to wait too.
//! - An app gets the cable when nobody uses it, or when the person said that whoever does has to go. It never hears who that
//!   is, nor anything that they say.
//! - When it is dropped, all that the app did is over, and the console is back.

#![no_std]
#![forbid(unsafe_code)]

mod allowed;
mod cable;
mod computer;
mod guard;
mod leader;
mod place;
mod ring;
mod session;
mod terminal;
mod told;
mod typing;

pub use allowed::Allowed;
pub use cable::{Cable, Role};
pub use computer::{AppComputer, Port};
pub use guard::AppCable;
pub use leader::{AppLeader, LeadDesk, Unheard};
pub use place::Place;
pub use session::{AppSession, SessionDesk};
pub use terminal::{AppCommands, AppTerminal, TerminalDesk};
pub use told::Use;
pub use typing::{NoTyping, Step, Typing};

/// The longest text or bytes that come with one of the news.
pub const NEWS: usize = 1024;
