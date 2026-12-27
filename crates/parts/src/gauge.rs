// SPDX-License-Identifier: GPL-3.0-only

//! The BQ27220, which counts what goes in and out of the battery. It has to know the battery to say how full it is, and
//! forgets that when it has no power.

use core::fmt;

pub const ADDRESS: u8 = 0x55;

/// What [`DATA`] says after [`order::NUMBER`].
pub const NUMBER: u16 = 0x0220;

/// Where an order goes, and where its state is read.
pub const CONTROL: u8 = 0x00;
/// How warm it is, in tenths of a kelvin.
pub const TEMPERATURE: u8 = 0x06;
/// In millivolts.
pub const VOLTAGE: u8 = 0x08;
/// [`Flags`].
pub const FLAGS: u8 = 0x0a;
/// What goes in, in milliamperes, or what goes out when it is below zero.
pub const CURRENT: u8 = 0x0c;
/// What is left, and what fits today, in milliampere-hours.
pub const LEFT: u8 = 0x10;
pub const FITS: u8 = 0x12;
/// The minutes until it is empty, and until it is full. [`NEVER`] while it goes the other way.
pub const UNTIL_EMPTY: u8 = 0x16;
pub const UNTIL_FULL: u8 = 0x18;
pub const NEVER: u16 = u16::MAX;
/// How full the battery is, in percent.
pub const CHARGE: u8 = 0x2c;
/// How much of what fitted when it was new still does, in percent.
pub const HEALTH: u8 = 0x2e;
/// An [`Operation`].
pub const OPERATION: u8 = 0x3a;
/// The address of what to read or write in its memory.
pub const SELECT: u8 = 0x3e;
/// How much the battery held when it was new.
pub const DESIGN: u8 = 0x3c;
/// What was selected, or the answer to an order.
pub const DATA: u8 = 0x40;

/// Words that go to [`CONTROL`], except where it says otherwise.
pub mod order {
    pub const NUMBER: u16 = 0x0001;
    pub const SEAL: u16 = 0x0030;
    pub const RESET: u16 = 0x0041;
    /// [`DATA`](super::DATA) then has a [`Gauging`](super::Gauging).
    pub const GAUGING: u16 = 0x0056;
    /// To [`SELECT`](super::SELECT).
    pub const BEGIN_UPDATE: u16 = 0x0090;
    pub const END_UPDATE: u16 = 0x0091;
    pub const UNSEAL: [u16; 2] = [0x0414, 0x3672];
    pub const OPEN_ALL: [u16; 2] = [0xffff, 0xffff];
}

/// Whether a battery with this [`HEALTH`] is worn out. The limit is upstream's, `POWER_HEALTH_LOW_THRESHOLD` in
/// `power_service/power.c`.
pub const fn is_tired(health: u16) -> bool {
    health <= 70
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Full,
    Unsealed,
    Sealed,
}

#[derive(Clone, Copy)]
pub struct Operation(pub u16);

impl Operation {
    /// There is none while it starts.
    pub const fn access(self) -> Option<Access> {
        match (self.0 >> 1) & 0b11 {
            0b01 => Some(Access::Full),
            0b10 => Some(Access::Unsealed),
            0b11 => Some(Access::Sealed),
            _ => None,
        }
    }

    pub const fn has_started(self) -> bool {
        self.0 & (1 << 5) != 0
    }

    pub const fn is_updating(self) -> bool {
        self.0 & (1 << 10) != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Flags(pub u16);

impl Flags {
    /// So little is left that the device should turn itself off.
    pub const fn is_empty(self) -> bool {
        self.0 & 1 << 1 != 0
    }

    pub const fn has_battery(self) -> bool {
        self.0 & 1 << 3 != 0
    }
}

/// How the counting goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Gauging(pub u16);

impl Gauging {
    /// The battery should go from full to empty once, for the gauge to measure it again.
    pub const fn needs_conditioning(self) -> bool {
        self.0 & 1 << 7 != 0
    }

    /// At the end of this discharge it learns again how much fits.
    pub const fn is_learning(self) -> bool {
        self.0 & 1 << 15 != 0
    }
}

/// With all of its bits, for whoever looks for a fault.
impl fmt::Debug for Gauging {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#06x}", self.0)?;
        if self.needs_conditioning() {
            f.write_str(", needs conditioning")?;
        }
        if self.is_learning() {
            f.write_str(", learns how much fits")?;
        }
        Ok(())
    }
}

/// Tenths of a degree Celsius, from what [`TEMPERATURE`] says.
pub const fn celsius(kelvin: u16) -> i16 {
    /// 273.1, as upstream has it.
    const FREEZING: i32 = 2731;
    (kelvin as i32 - FREEZING) as i16
}

/// Whether it goes by the first of the batteries it can know, from what [`CONTROL`] says.
pub const fn is_first_battery(control: u16) -> bool {
    control & 0b111 == 0
}

/// One value of its memory.
#[derive(Clone, Copy)]
pub struct Entry {
    address: u16,
    value: Value,
}

#[derive(Clone, Copy)]
enum Value {
    Byte(u8),
    Word(u16),
}

impl Entry {
    const fn byte(address: u16, value: u8) -> Self {
        Self { address, value: Value::Byte(value) }
    }

    const fn word(address: u16, value: u16) -> Self {
        Self { address, value: Value::Word(value) }
    }

    /// What to write for [`DATA`] to have the value.
    pub const fn select(self) -> [u8; 3] {
        let [low, high] = self.address.to_le_bytes();
        [SELECT, low, high]
    }

    /// Whether this is the value, from the first two bytes of [`DATA`].
    pub fn is(self, data: [u8; 2]) -> bool {
        match self.value {
            Value::Byte(value) => value == data[0],
            Value::Word(value) => value.to_be_bytes() == data,
        }
    }

    /// What to write to change the value, with how many of these bytes count, and then what closes it.
    pub fn change(self) -> ([u8; 5], usize, [u8; 3]) {
        /// The register of the sum. The one after it has the length.
        const SUM: u8 = 0x60;
        let [register, low, high] = self.select();
        let ([first, second], length) = match self.value {
            Value::Byte(value) => ([value, 0], 4),
            Value::Word(value) => (value.to_be_bytes(), 5),
        };
        let change = [register, low, high, first, second];
        let sum = change[1..].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        // The length has the address, the value, the sum and itself, but not the register.
        (change, length, [SUM, !sum, length as u8 + 1])
    }
}

/// The battery that every Flipper comes with. The values are upstream's, from `furi_hal_power_config.c`.
pub const BATTERY: [Entry; 26] = [
    // How it counts.
    Entry::word(0x929b, 0x0d31),
    // What fits when full, and when new, in milliampere-hours.
    Entry::word(0x929d, 2100),
    Entry::word(0x929f, 2100),
    // How the voltage falls with the current and the temperature.
    Entry::word(0x92a3, 3679),
    Entry::word(0x92a9, 430),
    Entry::word(0x92ab, 334),
    Entry::word(0x92ad, 4626),
    Entry::word(0x92af, 408),
    Entry::byte(0x92b1, 11),
    Entry::byte(0x92b2, 0),
    // The voltage in millivolts, when full and after each tenth.
    Entry::word(0x92bd, 4044),
    Entry::word(0x92bf, 3905),
    Entry::word(0x92c1, 3807),
    Entry::word(0x92c3, 3718),
    Entry::word(0x92c5, 3642),
    Entry::word(0x92c7, 3585),
    Entry::word(0x92c9, 3546),
    Entry::word(0x92cb, 3514),
    Entry::word(0x92cd, 3477),
    Entry::word(0x92cf, 3411),
    Entry::word(0x92d1, 3299),
    // The voltages where it is empty, and nearly so.
    Entry::word(0x92b4, 3300),
    Entry::word(0x92b7, 3321),
    Entry::word(0x92ba, 3355),
    // The least current that counts, and the one below which it sleeps, in milliamperes.
    Entry::byte(0x91de, 1),
    Entry::word(0x9217, 1),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The sums were worked out by hand from upstream's `bq27220_parameter_check`: 0xff less all the bytes.
    #[test]
    fn a_change_is_closed_with_its_sum_and_length() {
        // 0x9d + 0x92 + 0x08 + 0x34 = 0x16b
        let (change, length, end) = Entry::word(0x929d, 2100).change();
        assert_eq!((&change[..length], end), (&[0x3e, 0x9d, 0x92, 0x08, 0x34][..], [0x60, 0x94, 6]));
        // 0xb1 + 0x92 + 0x0b = 0x14e
        let (change, length, end) = Entry::byte(0x92b1, 11).change();
        assert_eq!((&change[..length], end), (&[0x3e, 0xb1, 0x92, 0x0b][..], [0x60, 0xb1, 5]));
    }
}
