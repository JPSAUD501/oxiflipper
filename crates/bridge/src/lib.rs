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

mod from_pin;
mod line;
mod own;
mod tally;
mod to_pin;

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_header::Line;
use oxiflipper_ports::Bridge;
use oxiflipper_usb::{Driver, Raised, Serial, Signals};

use from_pin::FromPin;
pub use line::chosen;
use line::line;
pub use own::Own;
pub use tally::{Lost, Tally};
pub use to_pin::MOST;
use to_pin::ToPin;

/// The serial port on the pins. It starts as [`START`].
pub trait Wire {
    type Hears: Hears;
    type Speaks: Speaks;

    fn halves(&mut self) -> (&mut Self::Hears, &mut Self::Speaks);

    /// A line that the port cannot have changes nothing.
    fn change(&mut self, line: Line);
}

#[expect(async_fn_in_trait, reason = "all of it runs on one executor")]
pub trait Hears {
    /// Waits for the next thing. Nothing is lost when this is dropped.
    async fn hear(&mut self, room: &mut [u8]) -> Came;
}

#[expect(async_fn_in_trait, reason = "all of it runs on one executor")]
pub trait Speaks {
    /// Until the last bit is on the wire.
    async fn say(&mut self, bytes: &[u8]);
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

/// Is the adapter until it is dropped. The computer sees `port`, and `raise` puts RTS and DTR where they go.
pub async fn run<'d, D: Driver<'d>>(
    port: &mut Serial<'d, D>,
    wire: &mut impl Wire,
    mut raise: impl FnMut(Raised),
    how: &Bridge,
    tally: &Tally,
    own: &Own,
) -> ! {
    let _open = own.open(tally);
    let Serial { reader, writer, signals } = port;
    let signals = *signals;
    let lines = signals.follow_raised(|raised| {
        raise(raised);
        tally.raised(raised);
    });
    let speed = async {
        loop {
            let wanted = signals.wanted();
            tally.asked_for(wanted.coding.data_rate());
            signals.other_than(wanted).await;
        }
    };
    let bytes = async {
        let (mut to_pin, mut from_pin) = (ToPin::new(tally), FromPin::new(tally));
        let mut asked = Some(START);
        loop {
            let (hears, speaks) = wire.halves();
            let changed = async || until_other(&signals, how, asked).await;
            match select(to_pin.pass(reader, speaks, &signals, own, changed), from_pin.pass(hears, writer)).await {
                Either::First(()) => {}
                Either::Second(never) => never,
            }
            asked = line(how, signals.wanted().coding);
            if let Some(line) = asked {
                wire.change(line);
            }
        }
    };
    // The lines come first, so that a board that starts over does so before it hears anything.
    match select3(lines, speed, bytes).await {
        Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
    }
}

/// Waits until the computer asks for another line than this. One that asks for the same again disturbs nothing.
async fn until_other(signals: &Signals<'_>, how: &Bridge, asked: Option<Line>) {
    let mut known = signals.wanted();
    while line(how, known.coding) == asked {
        known = signals.other_than(known).await;
    }
}
