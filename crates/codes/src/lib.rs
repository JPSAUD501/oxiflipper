// SPDX-License-Identifier: GPL-3.0-only

//! The codes of remotes below 1 GHz as values, the files that keep them, and [`Codes`], the port to whoever knows how each
//! protocol does it.
//!
//! - [`Codes`] hears all protocols at once, reads and makes codes, and says them. It is the only thing here that needs
//!   the fifty protocols, and so the only one that is not here.
//! - [`Code`], [`Remote`], [`Fact`] and [`Secret`] are what goes through it.
//! - [`Search`] and [`SecretReader`] find the key of a maker on the card, and [`Sealer`] encrypts such a file.
//! - [`SubReader`] reads a `.sub` file, and [`Radio::lines`] with [`Code::lines`] writes one.
//! - [`Recorder`] and [`Player`] pass a recording between the radio and the card.
//!
//! The protocols are apart because they are the largest piece of Sub-GHz, and there is one copy of them on the device,
//! which the parts of the area on the card all use. So a screen or a work names this crate, by way of
//! `oxiflipper_ports::codes`, and never `protocols/subghz`.
//!
//! Nothing here knows a radio, a screen or a card. Pulses and pieces of files come in, and the same goes out.
//! The behavior is that of Momentum, whose `lib/subghz` and `applications/main/subghz` were read for it.

#![no_std]
#![forbid(unsafe_code)]

mod bin_raw;
mod code;
mod codes;
mod fact;
mod file;
mod keys;
mod last;
mod owner;
mod preset;
mod protocol;
mod raw;
mod remote;
mod seal;
mod settings;
mod strength;

pub use bin_raw::{BinRaw, BinRawFinder, BinRawSender, ShortPulse};
pub use code::{Code, Extra, Maker, Name, Pace};
pub use codes::{Codes, SILENCE, Saying};
pub use fact::{Action, Alert, Channel, Device, Event, Fact, Model, PinKey, Serial, State, Switch, Switches};
pub use file::{Edit, Lines, Position, Radio, RadioReader, Saved, Signal, SubReader, lines};
pub use keys::{Cipher, Learning, MakerKey, SecretReader, Secrets};
pub use last::{Feedback, Hidden, LastSettings, LastSettingsReader, Repeater};
pub use owner::{Lock, Needs, Owner, Search, Secret};
/// What the radio hears goes through it before [`Codes`].
pub use oxiflipper_signal::Debounce;
pub use preset::{Preset, Registers};
pub use protocol::{Group, Protocol, Selection};
pub use raw::{Player, RawReader, Recorder, Recording, Text};
pub use remote::{Key, New, Press, Refused, Remote, Sending, Step};
pub use seal::{Sealed, Sealer};
pub use settings::{Settings, SettingsReader, is_frequency, real_frequency};
pub use strength::{Gate, Hopper, Quality, Strength};
