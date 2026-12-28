// SPDX-License-Identifier: GPL-3.0-only

//! The device that a Flipper is to a computer: a keyboard, a mouse and media keys in one, by cable or by Bluetooth.
//!
//! It has the reports, how the device describes itself, and who it says it is. Sending them is up to whoever has the
//! cable or the radio. A computer sees the same device as with Momentum, so what it learned of it stays right.

#![no_std]
#![forbid(unsafe_code)]

mod descriptor;
mod identity;
mod keys;
mod report;
mod settings;

pub use descriptor::{bluetooth, usb};
pub use identity::{AppAddress, BluetoothIdentity, DiskIdentity, UsbIdentity};
pub use keys::{Buttons, Key, Media, Modifiers};
pub use oxiflipper_bluetooth::{Address, Name, Pairing};
pub use report::{Bytes, Keyboard, Lamps, Link, Mouse, Report, Slots};
pub use settings::{RemoteSettings, RemoteSettingsReading};
