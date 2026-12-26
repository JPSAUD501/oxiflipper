// SPDX-License-Identifier: GPL-3.0-only

//! What an app reads about the device itself, with [`Device`](crate::Device).

use crate::{Pin, Right, SerialPort};

/// Something that the device says of itself. It is a text, in the same words that a program on a computer reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    /// What the firmware is called.
    Firmware,
    /// The version of the firmware, as the person reads it in the settings. That of the app is its own.
    Version,
    /// The number that the factory gave this chip and no other, as 16 digits in hex. It stays the same when the person
    /// gives the device another name. For a secret it is only a part: whoever has the device can read it.
    Chip,
}

impl Fact {
    /// What the app needs to read it. Only what tells the device of one person from that of another has one.
    pub const fn right(self) -> Option<Right> {
        match self {
            Self::Firmware | Self::Version => None,
            Self::Chip => Some(Right::Identity),
        }
    }
}

/// The battery as the chip that counts it sees it. How full it is and whether it charges is in
/// [`With::battery`](crate::With::battery), at any time and for nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BatteryDetails {
    pub millivolts: u16,
    /// Below zero is that it feeds the device, and above that it charges.
    pub milliamperes: i16,
    /// In tenths of a degree Celsius.
    pub temperature: i16,
    /// How much is in it, in mAh.
    pub left: u16,
    /// How much it holds when it is full, in mAh.
    pub fits: u16,
    /// How much of what it held as a new one that is, in percent.
    pub health: u8,
}

/// Where the person has their modules, as they said in the settings. An app that talks to one of these begins there, and
/// does not ask again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Modules {
    /// The board with Wi-Fi.
    pub wifi: SerialPort,
    /// The receiver of GPS.
    pub gps: SerialPort,
    /// The pin that chooses the nRF24 radio, for [`SpiSettings::select`](crate::SpiSettings::select): one of
    /// [`A4`](Pin::A4) and [`C3`](Pin::C3).
    pub nrf24: Pin,
}

impl Default for Modules {
    /// Where nearly every module has its wires.
    fn default() -> Self {
        Self { wifi: SerialPort::Main, gps: SerialPort::Main, nrf24: Pin::A4 }
    }
}
