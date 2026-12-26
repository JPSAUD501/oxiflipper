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

/// Whether the cable feeds the battery. A full one that is still on the cable counts, as it does upstream.
pub const fn is_charging(status: u8) -> bool {
    status & 0b0001_1000 != 0
}
