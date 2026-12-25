// SPDX-License-Identifier: GPL-3.0-only

//! What a Flipper is to the computer at its cable: one thing at a time.
//!
//! [`Serial`] is one port or two, for the command line, for agents and for the bridge to a UART. [`Keyboard`] is also a
//! mouse and media keys. [`SecurityKey`] is for logins, [`Disk`] is an image file, and [`CardReader`] has a smart card that
//! is a program. Each starts from the hardware's driver and a [`Room`], and gives a [`Device`] that somebody has to run
//! while the role lasts. Without any of them the computer sees nothing.
//!
//! [`Cable`] says whose turn it is: a job borrows the cable for its role, and when it ends or is dropped the command line
//! gets it back.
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
//!   there it has one that cannot be read. It answers every message, and a card that was turned off is off.

#![no_std]
#![forbid(unsafe_code)]

mod cable;
mod card_reader;
mod device;
mod disk;
mod hid;
mod keyboard;
mod line;
mod security_key;
mod serial;

pub use cable::{Cable, Loan};
pub use card_reader::{CardReader, CardReaderState, READER, Slot, SmartCard};
pub use device::{Device, Room};
pub use disk::{Disk, DiskState, Ended};
pub use embassy_usb::{
    class::{
        cdc_acm::{LineCoding, ParityType, StopBits},
        msc::device::AsyncBlockDevice,
    },
    driver::Driver,
};
pub use keyboard::{Keyboard, KeyboardState, Unsent};
pub use line::Line;
pub use security_key::{SecurityKey, SecurityKeyState};
pub use serial::{Reader, Serial, SerialState, Signals, Visit, Wanted, Writer};

/// The computer is not there: the cable is out, the computer sleeps, or it has not set the device up yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

/// How long the computer has to see nothing before the next role, to notice that it is another device.
pub const GAP: embassy_time::Duration = embassy_time::Duration::from_millis(500);

/// Who made it, for every role that is a Flipper to the computer.
const MANUFACTURER: &str = "Flipper Devices Inc.";
/// The number of ST, which made the chip.
const VENDOR: u16 = 0x0483;
/// The release of the device. Nothing looks at it.
const RELEASE: u16 = 0x0100;
