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
mod command;
mod day;
mod device;
mod disk;
mod files;
mod folders;
mod foot;
mod game_over;
mod hardware;
mod known;
mod log;
mod naming;
mod next;
mod not_saved;
mod note_name;
mod path;
mod random;
mod rights;
mod scene;
mod secrets;
mod seen;
mod shipped;
mod sound;
mod time;
mod typing;
mod when;
mod words;

pub use about::{About, Group, License, Origin};
pub use app::{Answer, App, Ask, Bytes, Change, MOST_FACTS, OldFile, With, is_closed_known};
pub use command::{Command, Word};
pub use day::is_day;
pub use device::{BEATS, Battery, Deed, Device, Glow, Kind, NoRandom};
pub use disk::NewDisk;
pub use files::{Entry, Fault, Files, Over, Space, Trouble, read_lines, save_lines};
pub use folders::{Copying, Erasing, Walk, free_file, path_in};
pub use foot::{Mark, draw_foot, draw_key, draw_mark, key_width};
pub use game_over::{AtEnd, GameOver};
pub use hardware::{
    AppIdentity, Ban, Band, BitShape, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService, Button, Buttons,
    By, CARD_ANSWER, Came, CardId, ContactKey, ContactKeys, DataBits, DiskIdentity, Drive, Ending, Endpoint,
    EndpointKind, Family, Flaw, Frequency, Hardware, I2C_STEPS, I2c, I2cAddress, I2cStep, Infrared, KeyRole,
    LONGEST_COMMAND, Lasts, Layer, Leader, Leaves, Led, MADE, MESSAGE, Making, Missing, Mistake, Nature, News, Nfc,
    NfcCard, NoHardware, ON_BUS, OnBus, OneWire, PULSES, Parity, Part, Pin, Pins, Power, Pull, Radio, Refusal, Region,
    Request, Rfid, Role, Sent, Serial, SerialPort, SerialSettings, Session, Shift, SmartCard, Spi, SpiMode,
    SpiSettings, Stops, SubGhz, Technology, Terminal, Try, Tuning, Usb, UsbClass, UsbInterface, UsbRole, Way, Which,
    WireChip, WireTalk,
};
pub use known::{BatteryDetails, Fact, Modules};
pub use log::{LONGEST_LOG, LogLevel};
pub use naming::{NamedBy, Naming};
pub use next::Next;
pub use not_saved::{NotSaved, try_again};
pub use note_name::{key_named, name_of_key};
/// Names, pairings and characteristics, for [`Bluetooth`].
pub use oxiflipper_bluetooth as bluetooth;
/// What a smart card says and hears, for [`UsbRole::SmartCard`].
pub use oxiflipper_ccid as ccid;
/// What the firmware has for its own screens: the colors of [`Device::light`], whether two paths are one, and names for
/// files that nobody typed.
pub use oxiflipper_design::{Hsv, NameWords, NewName, Rgb, inside, is_same_path};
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
/// Which names the device deletes when nobody goes on with the file. An app gives its own files such a name, right in its
/// folder, until they are whole.
pub use oxiflipper_storage::is_draft;
/// Codes and presets, for [`SubGhz`].
pub use oxiflipper_subghz as subghz;
/// Keys, colors and the cursor, for [`Terminal`].
pub use oxiflipper_terminal as terminal;
/// What was typed after the name of a command, for [`News::Command`].
pub use oxiflipper_terminal::Arguments;
pub use path::{file_named, name_of};
pub use random::Random;
pub use rights::{Right, Rights};
pub use scene::{Card, Reply, Scene, Step};
pub use secrets::{Block, Crypt, KeyMark, NoKey, OtherKey, SLOTS};
pub use seen::{Seen, as_nothing};
pub use shipped::{Shipped, shipped_name};
pub use sound::{NOTES, Note, Pitch, RATES, SAMPLES, Sound};
pub use time::{Clock, DateTime, Hours, Order, Weekday};
pub use typing::{End, STROKES, Stroke, Through, Typed};
pub use when::When;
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

/// The bytes of protobuf, for an app that talks to something that speaks it. A message is a type of the app that takes and
/// gives its fields one by one.
pub mod protobuf {
    pub use oxiflipper_protocol::{Broken, Read, Value, Write, Writer, read};
}
