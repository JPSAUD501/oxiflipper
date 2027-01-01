// SPDX-License-Identifier: GPL-3.0-only

//! What stands behind the commands of the cable that are not always there.
//!
//! `oxiflipper-device` has the words of the command line, and one door for each area. Here is what opens those doors: each
//! one turns what a command asks into a work of the area, the same that its screens and a paired program ask for, and
//! what the job finds into what the command prints. No reader and no sender is here.
//!
//! ```text
//! the command line -> Caller -> Meeting -> the commands of an area -> its door -> Station -> the job, over the ports
//!                       |          |        `------------------- in a file of the card -------------------------'
//!                     Turns <-> Host: the shell and the runners of the device
//! ```
//!
//! Commands of an area, their door and their job are one future, `serve_infrared` and the others. It is not in the
//! firmware but on the card, and [`Calls`] has what the two sides say to each other: a line goes there as text, and the
//! answer comes back so. It is there twice for each command. First without a driver, only to read the line, because the
//! person may have to say yes before anything begins and nobody has the memory meanwhile. Then with all that it needs.
//! The commands about files and about the device itself need no driver, so they come once, and stay a moment for the next
//! line of a script.
//!
//! Only one command goes on at a time, and it takes its area as a [loan](oxiflipper_app::Loan) from the runners of the
//! screens. So whoever comes second hears who has the radio, on both sides. While a command has something, the display
//! shows that a program acts, and the Back that stops a paired program stops the command.
//!
//! The pins of the header are the one thing that stays when its command is over, and they are not only for commands: each
//! program that sends the old messages has a [`PinsDoor`] of its own. [`Turns::keep_pins`] keeps them so, the display
//! shows them for as long as somebody has any, and Back lets go of all of them.
//!
//! No screen tests the radio of the second core, so `bt` has no job. [`serve_bluetooth`] asks the driver itself.
//!
//! An NFC field that a command keeps on is the exception to its end: the code and the radio stay for the next command of
//! its kind, and any other one ends that first.
//!
//! What a job finds goes to the command piece by piece. When the cable is slow the job waits for it, and nothing is
//! gathered here.

#![no_std]
#![forbid(unsafe_code)]

mod bluetooth;
mod buzzer;
mod calls;
mod chat;
mod contacts;
mod errands;
mod infrared;
mod meeting;
mod nfc;
mod own;
mod pins;
mod rfid;
mod station;
mod subghz;
mod taking;
mod turns;
mod unpacking;
mod updates;

pub use bluetooth::serve_bluetooth;
pub use buzzer::{BuzzerDrivers, serve_buzzer};
pub use calls::{Absent, Caller, Calls, Family, Wanted};
pub use contacts::{ContactsDrivers, serve_contacts};
pub use errands::Errands;
pub use infrared::{InfraredDrivers, InfraredLight, serve_infrared, serve_infrared_files, serve_infrared_universal};
pub use nfc::{
    CardWork, CardWorks, NfcDrivers, NfcFileDrivers, serve_nfc, serve_nfc_files, serve_nfc_pages, serve_nfc_scan,
};
pub use own::{serve_device, serve_files};
pub use pins::{HeldPins, PinsDoor, PinsDrivers, serve_pins};
pub use rfid::{RfidDrivers, serve_rfid, serve_rfid_acts, serve_rfid_raw, serve_rfid_writes};
pub use subghz::{
    SubGhzDrivers, serve_subghz, serve_subghz_chat, serve_subghz_files, serve_subghz_keys, serve_subghz_sends,
};
pub use taking::Takes;
pub use turns::{Host, Turns};
pub use unpacking::{UnpackDrivers, Unpacking, serve_unpacking};
pub use updates::{Offers, UpdateDrivers, serve_copies, serve_updates};

use core::fmt;

pub use oxiflipper_area_infrared::Light;
use oxiflipper_area_infrared::Through;
use oxiflipper_ports::Limits;
use oxiflipper_ports::codes::Step;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;

/// What the person chose on the screens that a command follows too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Where the infrared light goes out.
    pub infrared: Through,
    /// Of what is measured, such as the temperature of an animal.
    pub is_metric: bool,
    /// Whether they look for what is wrong with the device.
    pub is_debug: bool,
    /// Where the device may send.
    pub limits: Limits,
    /// How far the counter of a remote goes with each press.
    pub counter: Step,
    /// Whether the device makes no sound at all.
    pub is_silent: bool,
    /// Of the speaker, in percent.
    pub volume: u8,
}

impl Settings {
    pub const USUAL: Self = Self {
        infrared: Through::Inside,
        is_metric: true,
        is_debug: false,
        limits: Limits::Region,
        counter: Step::By(1),
        is_silent: false,
        volume: 100,
    };
}

impl Default for Settings {
    fn default() -> Self {
        Self::USUAL
    }
}

pub(crate) fn ended(result: Result<(), ProblemCode>) -> Ending {
    result.map_or_else(Ending::Failed, |()| Ending::Done)
}

/// Text that a command prints. What there is no room for is left out.
pub(crate) struct Paper<'i> {
    into: &'i mut [u8],
    len: usize,
}

impl<'i> Paper<'i> {
    pub(crate) const fn new(into: &'i mut [u8]) -> Self {
        Self { into, len: 0 }
    }

    pub(crate) const fn len(&self) -> usize {
        self.len
    }
}

impl fmt::Write for Paper<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let rest = self.into.get_mut(self.len..).unwrap_or_default();
        let end = text.floor_char_boundary(rest.len());
        for (place, byte) in rest.iter_mut().zip(text.bytes().take(end)) {
            *place = byte;
        }
        self.len += end;
        if end == text.len() { Ok(()) } else { Err(fmt::Error) }
    }
}

/// How much of a text there was room for.
pub(crate) fn keep(text: &str, into: &mut [u8]) -> usize {
    let mut into = Paper::new(into);
    let _ = fmt::Write::write_str(&mut into, text);
    into.len()
}
