// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Power;

/// Something that who builds radios does with one. The first two transmit, so they only start when a person asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Test {
    /// A carrier that says nothing.
    Carrier { channel: Channel, power: Power },
    /// The same packet, again and again. When it ends, [`News::Counted`](crate::News::Counted) says how many there were.
    Send { channel: Channel, pattern: Pattern, speed: Speed },
    /// Counts the packets of another device that does [`Test::Send`], and says how strong the air is meanwhile.
    Listen { channel: Channel, speed: Speed },
    /// How strong what is in the air is, as [`News::Strength`](crate::News::Strength), four times a second.
    Strength { channel: Channel },
}

/// One of the 40, from 0 at 2402 MHz to 39 at 2480 MHz.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Channel(u8);

/// What is in the packets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Pattern {
    /// Bits that look random, and go round after 511.
    Random = 0,
    /// 11110000
    FourAndFour = 1,
    /// 10101010
    OneAndOne = 2,
    /// The same as the first, and round after 32767.
    RandomLong = 3,
    Ones = 4,
    Zeros = 5,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Speed {
    OneMegabit = 1,
    TwoMegabits = 2,
}

/// Only the full stack has the tests, and only while the device is [`Role::Alone`](crate::Role::Alone).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unsupported;

impl Channel {
    pub const fn new(number: u8) -> Option<Self> {
        if number < 40 { Some(Self(number)) } else { None }
    }

    pub const fn number(self) -> u8 {
        self.0
    }
}

/// In dBm, from the three bytes that the radio has for it. ST does not say what they are: this is what upstream makes of
/// them (`furi_hal_bt_get_rssi`).
pub(crate) fn strength([low, high, gain]: [u8; 3]) -> i16 {
    let mut raw = i32::from(u16::from_le_bytes([low, high]));
    if raw == 0 || gain > 11 {
        return -127;
    }
    let mut dbm = i32::from(gain) * 6 - 127;
    while raw > 30 {
        dbm += 6;
        raw >>= 1;
    }
    (dbm + ((417 * raw + 18080) >> 10)) as i16
}
