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
mod day;
mod device;
mod disk;
mod files;
mod folders;
mod hardware;
mod known;
mod log;
mod naming;
mod next;
mod path;
mod random;
mod rights;
mod scene;
mod shipped;
mod sound;
mod time;
mod typing;
mod words;

pub use about::{About, Group, License, Origin};
pub use app::{Answer, App, Ask, Bytes, Change, MOST_FACTS, OldFile, With};
pub use day::is_day;
pub use device::{BEATS, Battery, Deed, Device, Glow, Kind, NoRandom, Rgb};
pub use disk::NewDisk;
pub use files::{Entry, Fault, Files, Over, Space, Trouble, read_lines, save_lines};
pub use folders::{Copying, Erasing, Walk, free_file, path_in};
pub use hardware::{
    AppIdentity, Ban, Band, BitShape, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService, Buttons, By, Came,
    CardId, ContactKey, ContactKeys, DataBits, DiskIdentity, Drive, Ending, Endpoint, EndpointKind, Family, Flaw,
    Frequency, Hardware, I2C_STEPS, I2c, I2cAddress, I2cStep, Infrared, KeyRole, LONGEST_COMMAND, Lasts, Layer, Leaves,
    MADE, Making, Missing, Nature, News, Nfc, NfcCard, NoHardware, ON_BUS, OnBus, OneWire, PULSES, Parity, Part, Pin,
    Pins, Power, Pull, Radio, Refusal, Region, Request, Rfid, Role, Sent, Serial, SerialPort, SerialSettings, Shift,
    Spi, SpiMode, SpiSettings, Stops, SubGhz, Technology, Terminal, Try, Tuning, Usb, UsbClass, UsbInterface, UsbRole,
    Way, Which, WireChip, WireTalk,
};
pub use known::{BatteryDetails, Fact, Modules};
pub use log::{LONGEST_LOG, LogLevel};
pub use naming::{NamedBy, Naming};
pub use next::Next;
/// Names, pairings and characteristics, for [`Bluetooth`].
pub use oxiflipper_bluetooth as bluetooth;
/// The keys of a computer, for [`Stroke`], and what is pressed, for [`Usb`] and [`Bluetooth`].
pub use oxiflipper_hid as hid;
/// The keys that are held to a reader and all that is on 1-Wire, for [`ContactKeys`] and [`OneWire`].
pub use oxiflipper_ibutton as ibutton;
/// The signals of remotes, for [`Infrared`].
pub use oxiflipper_infrared as infrared;
/// Frames, readers and cards of 13.56 MHz, for an app that talks to them in its own way: [`Nfc::be_reader`] and
/// [`Role::Frames`].
pub use oxiflipper_nfc as nfc;
/// The cards of 125 kHz, for [`Rfid`].
pub use oxiflipper_rfid as rfid;
/// What such a card says, in both languages.
pub use oxiflipper_rfid_words as rfid_words;
/// Marks, pauses and carriers, for all that sends or listens.
pub use oxiflipper_signal as signal;
/// Codes and presets, for [`SubGhz`].
pub use oxiflipper_subghz as subghz;
pub use path::{file_named, name_of};
pub use random::Random;
pub use rights::{Right, Rights};
pub use scene::{Card, Reply, Scene, Step};
pub use shipped::{Shipped, shipped_name};
pub use sound::{NOTES, Note, Pitch, RATES, SAMPLES, Sound};
pub use time::{Clock, DateTime, Hours, Order, Weekday};
pub use typing::{End, STROKES, Stroke, Through, Typed};
pub use words::{Both, Language, Units};

/// The families of 13.56 MHz of which an app may want more than the file that [`Nfc::read`] makes: with a password or a key
/// that the person gives, one block of many, or a dialog that goes on after the reading. Each has readers for
/// [`Nfc::run`].
pub mod cards {
    pub use oxiflipper_felica as felica;
    pub use oxiflipper_iso15693 as iso15693;
    pub use oxiflipper_slix as slix;
    pub use oxiflipper_st25tb as st25tb;
}
