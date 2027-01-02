// SPDX-License-Identifier: GPL-3.0-only

//! What crosses between the firmware and an app that it does not trust, and the half of it that runs in the app.
//!
//! The two were built apart, maybe with years between them, so nothing here counts on how a type lies in memory. Each
//! message is a row of bytes that both sides write and read by the same rules. The [`DESK`] is the one piece of memory
//! that both use: it belongs to the app, and the firmware copies a message out of it before it looks at what it says.
//!
//! What it means and why it is like this is in docs/architecture/sandbox.md.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod air;
mod asked;
mod bluetooth;
mod card;
mod cards;
mod computer;
mod device;
mod event;
mod hardware;
mod inside;
mod log;
mod news;
mod nfc;
mod one_wire;
mod report;
mod request;
mod said;
mod sound;
#[cfg(test)]
mod tests;
mod view;
mod wire;
mod wires;

pub use air::{AirNews, LONGEST_MADE, Lengths, OnAir, read_pulses};
pub use asked::{Asked, What};
pub use bluetooth::{LONGEST_ROLE, OnBluetooth, RoleBytes, answer_bluetooth};
pub use card::{Card, CardCommand, LONGEST_CARD, Written};
pub use cards::{KeyUse, Piece, RfidUse};
pub use computer::{Computer, ComputerNews, UsbRoleBytes, answer_computer};
pub use device::{Beats, LONGEST_STROKES, read_strokes};
pub use event::{Answer, Called, Event, LONGEST_NAME};
pub use hardware::{Item, ROW, Rest, Row, put_answer, read_answer};
pub use inside::{Firmware, Inside, LONGEST_TOLD, TooMuch};
pub use news::{
    PutOwn, Told, put_air_news, put_computer_news, put_end, put_news, put_nfc_news, put_no_news, put_pin_news,
};
pub use nfc::{Families, LONGEST_FACTS, NfcNews, NfcRequest, Wave, read_facts};
pub use one_wire::{Commands, WireUse};
pub use request::{BLOCKS, NO_MORE, Reply, Request, entries, put_entry, put_reply, read_reply};
pub use said::{Asks, Did, Ends, Said, Wish};
pub use sound::{LONGEST_SAMPLES, Tune, read_samples};
pub use view::show;
pub use wire::{Bad, Crosses, Reader, Writer};
pub use wires::{I2cAsk, PinNews, Steps, Ways, Wired};

/// The version of all that is in this crate. A message that changes, or a new one, makes it one more. The firmware goes on
/// reading what the versions from [`OLDEST`] on say, so an app never has to be built again for a newer firmware. Until the
/// first release nobody has an app, so all that is there by then is version 1.
pub const VERSION: u16 = 1;
/// The oldest version that this firmware still understands.
pub const OLDEST: u16 = 1;

/// How many bytes both sides have for their messages. The longest is a screen: a picture of the whole display takes 1,024,
/// and a list with the longest names that a card can have a little less than all of it.
pub const DESK: usize = 4096;
/// How much the firmware copies of a [`Request`], and answers at once.
pub const REQUEST: usize = 1024;

/// The ways out of an app, by the instruction `svc 0`. It begins with its first instruction, and with how long the first
/// [`Called`] is in `r0`. To come out, the number goes in `r0`, and how many bytes of the desk it wrote in `r1`. The answer
/// is how many bytes the firmware wrote there, in `r0`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    /// It did what it was called for, and says so with a [`Said`]. It gets the next [`Called`].
    Next,
    /// It needs something that only the firmware has, and says what with a [`Request`]. It gets the answer.
    Ask,
    /// It noticed a mistake of its own and cannot go on. In the place of a length it says where in its code that was, or 0
    /// when it does not know. It gets nothing any more.
    Fail,
    /// What it wanted to say is more than the desk has room for. It gets nothing any more.
    TooMuch,
}

impl Call {
    pub const fn number(self) -> u32 {
        match self {
            Self::Next => 0,
            Self::Ask => 1,
            Self::Fail => 2,
            Self::TooMuch => 3,
        }
    }

    pub const fn of(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Next),
            1 => Some(Self::Ask),
            2 => Some(Self::Fail),
            3 => Some(Self::TooMuch),
            _ => None,
        }
    }
}
