// SPDX-License-Identifier: GPL-3.0-only

//! The Flipper as an adapter from a serial port of the header to USB. [`run`] moves the bytes both ways and follows what
//! the program at the computer asks of the line. [`Tally`] keeps what a job hears of that.
//!
//! - **What the computer said before it changed the speed goes out at the old one,** and what it says after that at the
//!   new one. A program changes the speed when the hardware has all that it wrote, and that is at most two packets.
//! - **A message leaves in one piece,** if it has at most [`MOST`] bytes. A device on RS-485 takes a pause of two bytes for
//!   the end of a message.
//! - **What the device says itself, through [`Own`], goes out between two messages of the computer,** as one of its own.
//! - **RTS and DTR change one after the other,** as the program changed them, and as soon as the computer said so. A board
//!   with an ESP chip starts its loader by that order.
//! - **What is lost is counted,** also what nobody at the computer takes. Bytes from the computer wait there when the pins
//!   are slower, so they are only lost when the adapter ends while it has some.

#![no_std]
#![forbid(unsafe_code)]

mod adapter;
mod line;
mod own;
mod tally;

use core::{
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_header::Line;
use oxiflipper_ports::Bridge;
use oxiflipper_usb::{Raised, Serial};

pub use adapter::MOST;
use adapter::{Adapter, FromPin, ToPin};
pub use line::chosen;
pub use own::Own;
pub use tally::{Lost, Tally};

/// The pins: a serial port that starts as [`START`], and RTS and DTR.
pub trait Wire {
    /// The next thing. Nothing is lost when nobody asks again.
    fn poll_hear(&mut self, cx: &mut Context<'_>, room: &mut [u8]) -> Poll<Came>;

    /// Sends the first of these, and says how many. The ones before are on the wire already, up to their last bit.
    fn say(&mut self, bytes: &[u8]) -> usize;

    /// Ready once they are.
    fn poll_said(&mut self, cx: &mut Context<'_>) -> Poll<()>;

    /// A line that the port cannot have changes nothing.
    fn change(&mut self, line: Line);

    /// RTS and DTR go where the program at the computer wants them.
    fn raise(&mut self, raised: Raised);
}

/// What came of listening to the pins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    /// So many are at the start of the room.
    Bytes(usize),
    /// So many were damaged, or there was no place for them.
    Lost(u32),
    Quiet,
}

pub const START: Line = Line::at(115_200);

/// Is the adapter until it is dropped. The computer sees `port`.
pub async fn run(port: &mut Serial<'_>, wire: &mut dyn Wire, how: &Bridge, tally: &Tally, own: &Own) -> ! {
    let _open = own.open(tally);
    let raised = port.signals.raised();
    wire.raise(raised);
    tally.raised(raised);
    let mut adapter = Adapter { port, wire, how, tally, own, to_pin: ToPin::new(), from_pin: FromPin::new() };
    poll_fn(|cx| {
        adapter.go_on(cx);
        Poll::Pending
    })
    .await
}
