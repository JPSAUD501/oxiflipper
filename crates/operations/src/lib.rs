// SPDX-License-Identifier: GPL-3.0-only

//! What stands behind the commands of the cable that use a radio, the contacts or the speaker.
//!
//! `oxiflipper-device` has the words of the command line, and one door for each area. Here is what opens those doors: each
//! one turns what a command asks into a work of the area, the same that its screens and a paired program ask for, and
//! what the job finds into what the command prints. No reader and no sender is here.
//!
//! ```text
//! console -> commands of an area -> its door -> Station -> the job of the area, over the ports
//!                                                  |
//!                                  Host: the shell and the runners of the device
//! ```
//!
//! Only one command goes on at a time, and it takes its area as a [loan](oxiflipper_app::Loan) from the runners of the
//! screens. So whoever comes second hears who has the radio, on both sides. While a command has something, the display
//! shows that a program acts, and the Back that stops a paired program stops the command.
//!
//! The pins of the header are the one thing that stays when its command is over, and they are not only for commands: each
//! program that sends the old messages has a [`PinsDoor`] of its own. [`Station::keep_pins`] keeps them so, the display
//! shows them for as long as somebody has any, and Back lets go of all of them.
//!
//! No screen tests the radio of the second core, so `bt` has no job. [`BluetoothDoor`] asks the driver itself.
//!
//! An NFC field that a command keeps on is the exception to its end: the job stays for the next command of its kind, and
//! any other one ends it first.
//!
//! What a job finds goes to the command piece by piece. When the cable is slow the job waits for it, and nothing is
//! gathered here.

#![no_std]
#![forbid(unsafe_code)]

mod bluetooth;
mod buzzer;
mod chat;
mod contacts;
mod infrared;
mod nfc;
mod pins;
mod rfid;
mod station;
mod subghz;
mod taking;

pub use bluetooth::BluetoothDoor;
pub use buzzer::BuzzerDoor;
pub use chat::Talk;
pub use contacts::ContactsDoor;
pub use infrared::InfraredDoor;
pub use nfc::{Nfc, NfcDoor};
pub use pins::PinsDoor;
pub use rfid::RfidDoor;
pub use station::{Doing, Due, Host, Station};
pub use subghz::SubGhzDoor;
pub use taking::{Takes, Taking};

use core::fmt;

use oxiflipper_area_ibutton as area_ibutton;
use oxiflipper_area_infrared as area_infrared;
use oxiflipper_area_pins as area_pins;
use oxiflipper_area_rfid as area_rfid;
use oxiflipper_area_subghz as area_subghz;
use oxiflipper_console::Effect;
use oxiflipper_ports::codes::Step;
use oxiflipper_ports::{Limits, Tone};
use oxiflipper_ui::{Ending, Work as _};

/// What the person chose on the screens that a command follows too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Where the infrared light goes out.
    pub infrared: area_infrared::Through,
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

impl Default for Settings {
    fn default() -> Self {
        Self {
            infrared: area_infrared::Through::Inside,
            is_metric: true,
            is_debug: false,
            limits: Limits::Region,
            counter: Step::By(1),
            is_silent: false,
            volume: 100,
        }
    }
}

/// A work of one of the areas.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub(crate) enum Work {
    Infrared(area_infrared::Work),
    Rfid(area_rfid::Work),
    Ibutton(area_ibutton::Work),
    Subghz(area_subghz::Work),
    Talk(Talk),
    Tone(Tone),
    Pins(area_pins::Work),
    Nfc(Nfc),
}

impl Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Infrared(work) => work.effect(),
            Self::Rfid(work) => work.effect(),
            Self::Ibutton(work) => work.effect(),
            Self::Subghz(work) => work.effect(),
            Self::Talk(_) => Effect::Sends,
            Self::Tone(_) => Effect::Changes,
            Self::Pins(work) => work.effect(),
            Self::Nfc(work) => work.effect(),
        }
    }
}

/// What it finds.
#[allow(clippy::large_enum_variant, reason = "there are only a few, and no heap for them")]
pub(crate) enum Found {
    Infrared(area_infrared::Found),
    Rfid(area_rfid::Found),
    Ibutton(area_ibutton::Found),
    Subghz(area_subghz::Found),
    Pins(area_pins::Found),
    Nfc(nfc::Heard),
    /// The last one of each job that nobody stopped.
    Over(Ending),
}

impl From<Talk> for Work {
    fn from(talk: Talk) -> Self {
        Self::Talk(talk)
    }
}

impl From<Tone> for Work {
    fn from(tone: Tone) -> Self {
        Self::Tone(tone)
    }
}

macro_rules! areas {
    ($($name:ident: $work:ty, $found:ty;)*) => {$(
        impl From<$work> for Work {
            fn from(work: $work) -> Self {
                Self::$name(work)
            }
        }

        impl From<$found> for Found {
            fn from(found: $found) -> Self {
                Self::$name(found)
            }
        }
    )*};
}

areas! {
    Infrared: area_infrared::Work, area_infrared::Found;
    Rfid: area_rfid::Work, area_rfid::Found;
    Ibutton: area_ibutton::Work, area_ibutton::Found;
    Subghz: area_subghz::Work, area_subghz::Found;
    Pins: area_pins::Work, area_pins::Found;
    Nfc: Nfc, nfc::Heard;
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
