// SPDX-License-Identifier: GPL-3.0-only

//! What a job may ask of the device: to hear pulses, to read and keep files, to wait, to send, to be a key to log in, to
//! be the keyboard and the mouse of a computer, and to use what is wired to the header.
//!
//! Each port has two sides. A driver writes a trait whose functions never wait: they answer, or say that they will wake
//! the one who asked. A job uses a small type with `async` calls over a reference to that trait, such as [`Files`] over
//! [`Card`]. So a job never names a driver, and there is one copy of each driver however many jobs use it, also those
//! that come from the SD card.
//!
//! Every wait can be dropped, because Back stops whatever goes on. What a job borrowed rests again when it drops it, and
//! nothing here has to be closed by hand.
//!
//! All sides of a port run on one executor, so nothing here is made for two threads. The one thing that a driver takes out
//! of there is the card in [`Near::act`], and that asks for [`Send`].

#![no_std]
#![forbid(unsafe_code)]

mod apart;
mod asking;
mod backlight;
mod beacon;
pub mod bench;
mod card;
mod cipher;
mod clock;
pub mod codes;
mod coil;
pub mod computer;
pub mod contact;
pub mod disk;
mod ear;
pub mod ears;
mod emitter;
pub mod finding;
mod gps;
mod header;
mod here;
mod key_cable;
mod keyboard;
mod links;
pub mod log;
pub mod machine;
pub mod mods;
mod near;
mod packets;
pub mod parts;
mod person;
mod radio;
mod random;
mod reader;
mod serial;
mod settings;
mod speaker;
mod stop;
mod waker;
mod wires;

pub use apart::apart;
pub use asking::Asking;
pub use backlight::Backlight;
pub use beacon::{Beacons, LastingYes, Silent};
pub use card::{
    Ask, Card, Desk, DeskOf, Disk, Files, Folder, Found, Image, ImageSlot, Images, Listed, Missed, Opening, Path,
    PlainFiles, PlainSaving, ROOM, Saving, Sheet, Slot, Waiting, ask, but, close_image, open_image, refuse_late, serve,
    serve_image,
};
pub use cipher::{Block, Cipher, Direction, How, KeyDesk, KeySlot, Keys, NoCipher, Question};
pub use clock::{Clock, Ticks};
pub use coil::{Blanking, Coil, Loading, Reading, Watching};
pub use contact::{Answering, Contact, Hold};
pub use ear::{Ear, Heard, Listening};
pub use emitter::{Emitter, Late, Permit, Piece, Sender, Unsent};
pub use gps::{Gps, Receiving, SerialPins};
pub use header::{
    Connected, Drives, Fault, HeldPins, Holder, ModuleEnd, Modules, Pin, PinSet, Pins, Power, Pull, Supply, Taken, Use,
};
pub use here::{Errands, Here, Stand};
pub use key_cable::{CableLost, KeyCable, NoComputer, Plugged, User};
pub use keyboard::{Gone, Keyboard, Me, NotReady, Typing};
pub use links::{
    Deed, DeedState, LinkTrouble, LinkWay, Links, PEER_NAME, Peer, PeerKind, Stack, StackKind, StackVersion, Which,
};
pub use log::Log;
pub use near::{Field, Guise, Near, NearFault, Reach};
pub use packets::{Exchange, LONGEST_PACKET, Packet, Packets, RadioGone, Unheard};
pub use person::{Battery, Charge, Person, Sign};
pub use radio::{Air, Antenna, Band, Barred, Copies, Limits, Meter, Radio, Region, Tuning, Untuned, Used};
pub use random::{NoneLeft, Pool, Random};
pub use reader::{AtDoor, DoorCode, DoorNews, DoorReader, Unread};
pub use serial::{
    Bridge, BridgeNews, Bridging, Broken, ByteFormat, Computer, HeardByte, Parity, Passed, SerialBridge, SerialEar,
    SerialLine, SerialListening, StopBits, Uart,
};
pub use settings::{CHOSEN, Chosen, Settings, Store, Stored, Unkept};
pub use speaker::{Sounding, Speaker, Tone};
pub use stop::{Stop, Stopped};
pub use waker::WakerSlot;
pub use wires::{Bus, NoAnswer, Wires};
