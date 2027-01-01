// SPDX-License-Identifier: GPL-3.0-only

//! What a Flipper is to the computer at its cable: one thing at a time.
//!
//! [`Serial`] is one port or two, for the command line, for agents and for the bridge to a UART. [`Keyboard`] is also a
//! mouse and media keys. [`SecurityKey`] is for logins, [`Disk`] is an image file, and [`CardReader`] has a smart card that
//! is a program. What `oxiflipper-ports` asks of the last two is here too: [`Lender`] is the port of whoever lends a file
//! to the computer, and [`CardPort`] the one of a card.
//!
//! There is one [`Device`] for all of them, which somebody has to run while the role lasts. What makes it a keyboard or a
//! disk is the [`Role`] in its [`Room`], and the packets go through the [`Wires`] of the chip. Without any of them the
//! computer sees nothing.
//!
//! An app can be some of these too, and [`Own`], which is a device that only the app knows. It never waits, so between it
//! and the role there is a [`Desk`].
//!
//! [`Users`] says who has the cable, and so which of these the device is. A job claims it for its role, and when that ends
//! the command line is back.
//!
//! A computer reads the same of each role as from Momentum, byte by byte, because programs find the Flipper by that.
//! These are on purpose not as there:
//!
//! - The keyboard says that it can wake the computer, and can.
//! - It gets the lamps of the computer's keyboard. There the computer is refused when it tells them.
//! - No report is lost. There, one that the computer does not take in 4 ms is.
//! - Every report that the computer asks for is the one that it asked for.
//! - A port that was open when the computer went to sleep is open when it wakes. There, it is dead until a program opens
//!   it again.
//! - The card reader says that it gives 5 V, where there it says that it gives none, and names no serial number, where
//!   there it has one that cannot be read. It tells the computer when a card goes in or out, on one more endpoint. How it
//!   answers is in `oxiflipper-ccid`.

#![no_std]
#![forbid(unsafe_code)]

mod card_reader;
mod desk;
mod device;
mod disk;
mod hid;
mod image;
mod keyboard;
mod line;
mod login_desk;
mod own;
mod page;
mod security_key;
mod serial;
mod users;
mod wires;

pub use card_reader::{CardHeard, CardPort, CardReader, CardReaderState, CardRooms, Cards, KNOWN_READER, READER};
pub use desk::{Desk, Heard, LONGEST_REQUEST, PIECE};
pub use device::{Device, Looks, Request, Role, Room};
pub use disk::{BLOCK, Blocks, Disk, DiskNumber, DiskState, Ended};
pub use image::{ImageFile, Lender, Loan, Loans};
pub use keyboard::{Keyboard, KeyboardState, Lights, Unsent};
pub use line::{Computer, Line};
pub use login_desk::LoginDesk;
pub use own::{Own, OwnState, Shape};
pub use oxiflipper_ccid::Commands;
pub use page::Page;
pub use security_key::{SecurityKey, SecurityKeyState};
pub use serial::{
    LineCoding, ParityType, Raised, Reader, Serial, SerialState, Signals, StopBits, Visit, Wanted, Writer,
};
pub use users::{By, Claim, Guest, Look, Part, Plug, State, User, Users, Who};
pub use wires::{CONTROL_PACKET, Control, End, Event, Kind, Wires};

use core::{pin::pin, task::Context};

use embassy_time::{Duration, Instant, Timer};

/// The computer is not there: the cable is out, the computer sleeps, or it has not set the device up yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

/// How long the computer has to see nothing before the next role, to notice that it is another device.
pub const GAP: Duration = Duration::from_millis(500);

/// How long a role has to end when somebody else gets the cable: to let go of the keys, or to finish a block of a disk.
pub const ENDS_WITHIN: Duration = Duration::from_secs(1);

/// How long a program on the command line has to say goodbye when it has to go, so that whoever is at the other end knows
/// why. A starting point: it fits in [`ENDS_WITHIN`] together with the [`LAST_WORDS`].
pub const GOODBYE: Duration = Duration::from_millis(250);

/// How long what was written last has to reach the computer. It is for one that stopped reading: any other takes a packet
/// about every millisecond.
pub const LAST_WORDS: Duration = Duration::from_millis(100);

/// Who made it, for every role that is a Flipper to the computer.
const MANUFACTURER: &str = "Flipper Devices Inc.";
/// The number of ST, which made the chip.
const VENDOR: u16 = 0x0483;
/// The release of the device. Nothing looks at it.
const RELEASE: u16 = 0x0100;

/// Otherwise whoever asks is woken at that moment.
fn has_passed(cx: &mut Context<'_>, moment: Instant) -> bool {
    // A timer is never over the first time that it is asked.
    Instant::now() >= moment || pin!(Timer::at(moment)).poll(cx).is_ready()
}
