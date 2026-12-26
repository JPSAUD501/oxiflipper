// SPDX-License-Identifier: GPL-3.0-only

//! The BQ25896, which charges the battery and feeds the device.

pub const ADDRESS: u8 = 0x6b;

/// The register and what puts every other one back to how it starts.
pub const RESET: [u8; 2] = [0x14, 0x80];

/// The register of its state, which [`is_charging`] reads.
pub const STATUS: u8 = 0x0b;

/// Takes the battery away, which turns the device off when it is not on a cable. A key brings it back. The other bits are
/// as they are after [`RESET`].
pub const TURN_OFF: [u8; 2] = [0x09, 0b0110_0100];

/// Some bits of a register. The others stay as they are.
#[derive(Clone, Copy)]
pub struct Change {
    pub register: u8,
    bits: u8,
    value: u8,
}

/// What it needs after [`RESET`].
pub const START: [Change; 3] = [
    // Measure the voltages all the time.
    Change { register: 0x02, bits: 0b1100_0000, value: 0b1100_0000 },
    // Its watchdog would put every register back when nobody writes to it for a while.
    Change { register: 0x07, bits: 0b0011_0000, value: 0 },
    // For when it feeds what is on the header: 5.062 V, and at most 1.4 A.
    Change { register: 0x0a, bits: 0b1111_0111, value: 0b1000_0011 },
];

impl Change {
    /// The whole register, from what it has now.
    pub const fn over(self, old: u8) -> u8 {
        (old & !self.bits) | self.value
    }
}

/// The register of what it feeds, which [`is_feeding`] reads.
pub const FEED: u8 = 0x03;
/// The register of what went wrong since it was last read, which [`has_feed_fault`] reads.
pub const FAULTS: u8 = 0x0c;
/// The registers of the voltages, which [`battery_millivolts`] and [`has_cable`] read.
pub const BATTERY: u8 = 0x0e;
pub const CABLE: u8 = 0x11;

/// Feeds what is on the header out of the battery, or stops.
pub const fn feed(is_on: bool) -> Change {
    Change { register: FEED, bits: 0b0010_0000, value: (is_on as u8) << 5 }
}

/// The most that the header may draw: 2.15 A while it starts, for what fills up first, and else 1.4 A.
pub const fn feed_limit(is_start: bool) -> Change {
    Change { register: 0x0a, bits: 0b0000_0111, value: if is_start { 6 } else { 3 } }
}

pub const fn is_feeding(feed: u8) -> bool {
    feed & 0b0010_0000 != 0
}

/// The header drew too much, or the battery is too low for it.
pub const fn has_feed_fault(faults: u8) -> bool {
    faults & 0b0100_0000 != 0
}

/// While it feeds the header, its own 5 V look like a cable here.
pub const fn has_cable(cable: u8) -> bool {
    const LEAST: u16 = 4_500;
    cable & 0x80 != 0 && 2_600 + (cable & 0x7f) as u16 * 100 >= LEAST
}

pub const fn battery_millivolts(battery: u8) -> u16 {
    2_304 + (battery & 0x7f) as u16 * 20
}

/// Whether the cable feeds the battery. A full one that is still on the cable counts, as it does upstream.
pub const fn is_charging(status: u8) -> bool {
    status & 0b0001_1000 != 0
}
