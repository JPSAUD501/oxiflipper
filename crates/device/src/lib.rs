// SPDX-License-Identifier: GPL-3.0-only

//! What programs on a cable or on a phone ask of the device and of its files.
//!
//! They ask in two ways, and both are carried out here, over the same functions: in the commands of `oxiflipper-console`,
//! with [`BasicCommands`], [`DeviceCommands`] and [`FileCommands`], and in the messages that every Flipper knows, with
//! [`Messages`].
//!
//! It knows no hardware. The firmware opens two doors: [`Device`] for what the device is and does, and [`Card`] for the
//! files. Each area of the device that has commands of its own, such as [`rfid`] or [`subghz`], is a module with one
//! more door and the commands that go through it. Only values pass there: no crate of an area is known here. Every call
//! does a short piece, of a file or of a list, so several programs are served in turns and each can be stopped. A call
//! can also be dropped where it waits, and nothing is left half done on the card.
//!
//! A session is a shell with both commands, the messages, and the largest future that one of them waits in. Over the
//! driver of the card that is less than 10 KB on the chip, without the link. It stays so because a future borrows what
//! the session has already, such as the file that comes in, and carries no copy of it, and because what puts a text or an
//! answer together is never inlined into what waits for the card.
//!
//! The words, the order of the parts and the codes are those of Momentum, as qFlipper, the phone apps and the scripts
//! rely on them.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

/// Waits for this, or gives nothing when it is not here. The compiler keeps the code of all that an `async` function waits
/// for, whatever the condition around it says. In a plain function it does not.
macro_rules! only {
    ($is_here:expr, $work:expr) => {{
        let mut work = core::pin::pin!($work);
        core::future::poll_fn(|cx| {
            use core::{future::Future as _, task::Poll};
            if const { $is_here } { work.as_mut().poll(cx).map(Some) } else { Poll::Ready(None) }
        })
        .await
    }};
}

mod about;
mod basics;
mod commands;
mod door;
mod facts;
mod failure;
mod files;
mod kept;
mod keys;
mod messages;
mod part;
mod path;
mod tree;

pub mod apps;
pub mod bluetooth;
pub mod buzzer;
pub mod contacts;
pub mod infrared;
pub mod nfc;
pub mod pins;
pub mod rfid;
pub mod scripts;
pub mod secrets;
pub mod subghz;
pub mod updates;

pub use about::{AboutCommands, LIST as ABOUT};
pub use basics::BasicCommands;
pub use commands::{DeviceCommands, LIST as DEVICE};
pub use door::{
    Boot, Card, DateOrder, Device, End, Facts, Firmware, Gauge, HeapTrack, Hours, Keys, Light, LogLevel, Memory,
    Moment, NotOpen, Power, PowerDebug, Radio, Rail, Setting, Settings, State, Still, Task, Units, Unpacked,
};
pub use failure::Failure;
pub use files::{FileCommands, LIST as FILES};
pub use keys::{Move, Pressing, Watching, key_for};
pub use messages::{Messages, Round};
pub use path::{LONGEST_PATH, Path};
