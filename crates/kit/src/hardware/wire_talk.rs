// SPDX-License-Identifier: GPL-3.0-only

use crate::ibutton::{Command, Speed};

/// How [`OneWire::talk`](crate::OneWire::talk) goes over the wire.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WireTalk {
    pub speed: Speed,
    /// Whether it begins with a reset. Without one it goes on with the chip that was chosen before.
    pub has_reset: bool,
    /// For how many microseconds the wire is left alone and high between what is written and what is read, or at the end.
    /// At most [`LONGEST_PAUSE`](Self::LONGEST_PAUSE). A chip that takes its power from the wire uses it.
    pub pause: u32,
}

impl WireTalk {
    pub const LONGEST_PAUSE: u32 = 100_000;
}

impl Default for WireTalk {
    fn default() -> Self {
        Self { speed: Speed::Regular, has_reset: true, pause: 0 }
    }
}

/// Which chips [`OneWire::next_of`](crate::OneWire::next_of) looks for.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Which {
    #[default]
    All,
    /// Those whose number begins with this.
    Family(u8),
    /// Those that want attention, such as a thermometer beyond its limits.
    Alarmed,
}

/// The chip that the device is with [`OneWire::be`](crate::OneWire::be).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WireChip<'a> {
    /// All eight bytes, as [`ContactKey::Dallas`](crate::ContactKey::Dallas) has them.
    pub number: [u8; 8],
    pub knows_overdrive: bool,
    /// What it answers once it was chosen. How many there can be, and how much they say, is in
    /// [`Chip`](crate::ibutton::Chip).
    pub commands: &'a [Command<'a>],
}
