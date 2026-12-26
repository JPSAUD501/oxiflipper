// SPDX-License-Identifier: GPL-3.0-only

//! What an external app of ours is written with. An app is a value: keys, time, random numbers and files go in, and a
//! [`View`](oxiflipper_design::View), sound and light come out. It knows neither the shell nor the chip, so all of it runs on a
//! computer. How to write one is in docs/architecture/apps.md.
//!
//! An app implements [`App`] and calls the rest. So a new thing to ask for is one more [`Ask`], or one more method of
//! what [`With`] has, and a new thing to be told is a method of [`App`] that does nothing by itself. Neither changes the
//! apps that are there.

#![no_std]
#![forbid(unsafe_code)]

mod about;
mod app;
mod device;
mod disk;
mod files;
mod folders;
mod hardware;
mod naming;
mod path;
mod random;
mod rights;
mod scene;
mod sound;
mod time;
mod typing;
mod words;

pub use about::{About, Group, License, Origin};
pub use app::{Answer, App, Ask, Bytes, Change, OldFile, With};
pub use device::{BEATS, Battery, Deed, Device, Glow, Kind, NoRandom, Rgb};
pub use disk::NewDisk;
pub use files::{Entry, Fault, Files, Over, Space, Trouble, read_lines, save_lines};
pub use folders::{Copying, Erasing, Walk, free_file, path_in};
pub use hardware::{
    Ban, BitShape, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService, By, CardId, ContactKey, ContactKeys,
    DiskIdentity, Drive, Ending, Endpoint, EndpointKind, Family, Frequency, Hardware, I2c, Infrared, KeyRole, Lasts,
    Layer, Leaves, Missing, Nature, News, Nfc, NfcCard, NoHardware, OnBus, OneWire, PULSES, Parity, Part, Pin, Pins,
    Power, Pull, Radio, Refusal, Request, Rfid, Role, Sent, Serial, SerialPort, SerialSettings, Shift, Spi, SpiMode,
    SpiSettings, SubGhz, Technology, Terminal, Tuning, Usb, UsbClass, UsbInterface, UsbRole, Way,
};
pub use naming::{NamedBy, Naming};
/// Names, pairings and characteristics, for [`Bluetooth`].
pub use oxiflipper_bluetooth as bluetooth;
/// The keys of a computer, for [`Stroke`], and what is pressed, for [`Usb`] and [`Bluetooth`].
pub use oxiflipper_hid as hid;
/// The signals of remotes, for [`Infrared`].
pub use oxiflipper_infrared as infrared;
/// The cards of 125 kHz, for [`Rfid`].
pub use oxiflipper_rfid as rfid;
/// Marks, pauses and carriers, for all that sends or listens.
pub use oxiflipper_signal as signal;
/// Which names the device deletes when nobody goes on with the file. An app gives its own files such a name, right in its
/// folder, until they are whole.
pub use oxiflipper_storage::is_draft;
/// Codes and presets, for [`SubGhz`].
pub use oxiflipper_subghz as subghz;
pub use path::{file_named, name_of};
pub use random::Random;
pub use rights::{Right, Rights};
pub use scene::{Card, Reply, Scene, Step};
pub use sound::{NOTES, Note, Pitch, RATES, SAMPLES, Sound};
pub use time::{Clock, DateTime, Hours, Order, Weekday};
pub use typing::{End, STROKES, Stroke, Through, Typed};
pub use words::{Both, Language, Units};
