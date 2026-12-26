// SPDX-License-Identifier: GPL-3.0-only

//! The protocols of remotes below 1 GHz, and the files that keep them.
//!
//! - [`Receiver`] hears all protocols at once, and gives a [`Code`].
//! - [`Code::facts`] says what is in it, and [`Code::press`] what the remote would send next.
//! - [`Search`] and [`SecretReader`] find the key of a maker on the card, and [`Sealer`] encrypts such a file.
//! - [`SubReader`] reads a `.sub` file, and [`Radio::lines`] with [`Code::lines`] writes one.
//! - [`Recorder`] and [`Player`] pass a recording between the radio and the card.
//!
//! Nothing here knows a radio, a screen or a card. Pulses and pieces of files come in, and the same goes out.
//! The behavior is that of Momentum, whose `lib/subghz` and `applications/main/subghz` were read for it.

#![no_std]
#![forbid(unsafe_code)]

mod bin_raw;
mod code;
mod fact;
mod file;
mod history;
mod keeloq;
mod keys;
mod last;
mod owner;
mod preset;
mod protocol;
mod protocols;
mod raw;
mod receiver;
mod remote;
mod seal;
mod sender;
mod settings;
mod strength;

pub use bin_raw::{BinRaw, BinRawFinder, BinRawSender};
pub use code::{Code, Extra, Maker, Name, Pace};
pub use fact::{Action, Alert, Channel, Device, Event, Fact, Model, PinKey, State, Switch, Switches};
pub use file::{Edit, Position, Radio, RadioReader, Saved, Signal, SubReader};
pub use history::{Added, Heard, History, WhenFull};
pub use keys::{Cipher, Learning, MakerKey, SecretReader, Secrets};
pub use last::{Feedback, Hidden, LastSettings, LastSettingsReader, Repeater};
pub use owner::{Needs, Owner, Search, Secret};
pub use preset::{Preset, Registers};
pub use protocol::{Group, Protocol, Selection};
pub use raw::{Player, RawReader, Recorder, Recording, Text};
pub use receiver::{Debounce, Receiver, SILENCE};
pub use remote::{Key, New, Press, Refused, Remote, Sending, Step};
pub use seal::{Sealed, Sealer};
pub use sender::Sender;
pub use settings::{Settings, SettingsReader, is_frequency};
pub use strength::{Gate, Hopper, Strength};
