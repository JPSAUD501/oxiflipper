// SPDX-License-Identifier: GPL-3.0-only

//! The files that Momentum keeps its settings in, read and written as it does, so that a card brings the choices of a
//! person along in both directions.
//!
//! Nothing here opens a file. A [`Reading`] is given the bytes in pieces of any size and gives an [`Old`], and a
//! [`Writing`] gives the same file back. What a file says that cannot be used is named on the way, and stays as on a new
//! device.
//!
//! The files of one feature are with that feature: BadUSB, the remote, the pairings and the last frequency have theirs
//! in `protocols`.

#![no_std]
#![forbid(unsafe_code)]

mod checked;
mod device;
mod file;
mod options;
mod reading;
mod text;
mod writing;

pub use device::{
    Backlight, Color, Desktop, Infrared, Keys, Notification, Output, Percent, Power, Rainbow, SerialPort,
};
pub use file::{File, Old};
pub use options::Number;
pub use reading::{Reading, Say, Unusable};
pub use text::{
    BatteryIcon, BrowserPath, DeviceColor, MenuStyle, Momentum, Name, RadioLimits, ScreenColor, ScreenColorMode,
    SelectPin,
};
pub use writing::Writing;
