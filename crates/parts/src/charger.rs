// SPDX-License-Identifier: GPL-3.0-only

//! The BQ25896, which charges the battery, feeds the device, and can make 5 V for what is on the header.

pub const ADDRESS: u8 = 0x6b;

/// The register and what puts every other one back to how it starts.
pub const RESET: [u8; 2] = [0x14, 0x80];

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
    // For when it makes 5 V: 5.062 V, and at most 1.4 A.
    Change { register: 0x0a, bits: 0b1111_0111, value: 0b1000_0011 },
];

impl Change {
    /// Whether the cable may fill the battery. The device runs from the cable either way.
    pub const fn charge(may: bool) -> Self {
        Self { register: 0x03, bits: 1 << 4, value: (may as u8) << 4 }
    }

    /// Up to which voltage of the battery it charges, in millivolts. Upstream takes what is outside of these two for the
    /// nearer one, and 4.208 V is what the charger starts with.
    pub const fn charge_up_to(millivolts: u16) -> Self {
        const STEP: u16 = 16;
        let millivolts = match millivolts {
            ..LEAST_CHARGE => LEAST_CHARGE,
            MOST_CHARGE.. => MOST_CHARGE,
            _ => millivolts,
        };
        Self { register: 0x06, bits: 0b1111_1100, value: (((millivolts - LEAST_CHARGE) / STEP) as u8) << 2 }
    }

    /// Whether it makes 5 V from the battery.
    pub const fn five_volts(is_on: bool) -> Self {
        Self { register: 0x03, bits: 1 << 5, value: (is_on as u8) << 5 }
    }

    /// How much what is on the 5 V may take. What it takes as it starts can be more than later, so upstream allows
    /// 2.15 A then, and 1.4 A after [`STARTS_WITHIN`].
    pub const fn five_volts_limit(is_starting: bool) -> Self {
        Self { register: 0x0a, bits: 0b111, value: if is_starting { 0b110 } else { 0b011 } }
    }

    /// Cuts the battery off. Without a cable that is the end of everything at once, and the device is off. It comes back
    /// with Back, with a cable or with the alarm of the clock, and then the charger has forgotten this.
    pub const fn cut_off(is_off: bool) -> Self {
        Self { register: 0x09, bits: 1 << 5, value: (is_off as u8) << 5 }
    }

    /// The whole register, from what it has now.
    pub const fn over(self, old: u8) -> u8 {
        (old & !self.bits) | self.value
    }
}

/// In millivolts.
pub const LEAST_CHARGE: u16 = 3_840;
pub const MOST_CHARGE: u16 = 4_208;

/// How long the 5 V take to stand, in milliseconds.
pub const STARTS_WITHIN: u64 = 30;

/// Where [`State`] is.
pub const STATE: u8 = 0x0b;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing goes into the battery.
    Idle,
    /// The battery was so empty that it starts with little.
    Careful,
    Charging,
    /// The battery is full, and the cable is still there.
    Done,
}

/// What it says when something is wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Faults(u8);

impl Faults {
    /// The whole register.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The 5 V broke down: too much was taken from them, or the battery is nearly empty.
    pub const fn five_volts(self) -> bool {
        self.0 & 1 << 6 != 0
    }

    /// The battery has too high a voltage.
    pub const fn battery(self) -> bool {
        self.0 & 1 << 3 != 0
    }

    /// The cable gives too little or too much, the charger is too hot, or charging took too long.
    pub const fn charging(self) -> bool {
        self.0 & 0b11 << 4 != 0
    }

    /// The battery is too cold or too hot to charge.
    pub const fn temperature(self) -> bool {
        self.0 & 0b111 != 0
    }
}

/// What it does and measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub phase: Phase,
    /// It makes 5 V from the battery.
    pub has_five_volts: bool,
    /// What went wrong since the last time that somebody read it.
    pub faults: Faults,
    /// In millivolts, as the next ones.
    pub battery: u16,
    pub system: u16,
    /// What the sensor of the temperature of the battery has of its supply, in thousandths of a percent.
    pub sensor: u32,
    /// What comes in, or goes out while it makes 5 V. None without either.
    pub cable: Option<u16>,
    /// What goes into the battery, in milliamperes.
    pub current: u16,
}

impl State {
    pub const LENGTH: usize = 8;

    /// From all registers that start at [`STATE`]. The steps are those of its datasheet, as upstream has them in
    /// `bq25896.c`.
    pub const fn read([status, faults, _, battery, system, sensor, cable, current]: [u8; Self::LENGTH]) -> Self {
        const fn steps(register: u8, step: u16, first: u16) -> u16 {
            (register & 0x7f) as u16 * step + first
        }
        Self {
            phase: match status >> 3 & 0b11 {
                0b00 => Phase::Idle,
                0b01 => Phase::Careful,
                0b10 => Phase::Charging,
                _ => Phase::Done,
            },
            has_five_volts: status >> 5 == 0b111,
            faults: Faults(faults),
            battery: steps(battery, 20, 2304),
            system: steps(system, 20, 2304),
            sensor: (sensor & 0x7f) as u32 * 465 + 21_000,
            cable: if cable & 0x80 != 0 { Some(steps(cable, 100, 2600)) } else { None },
            current: steps(current, 50, 0),
        }
    }

    /// Something outside feeds the device. Below 4.5 V it is not a cable, and what upstream takes for none.
    pub const fn has_cable(&self) -> bool {
        const LEAST: u16 = 4_500;
        !self.has_five_volts && matches!(self.cable, Some(voltage) if voltage >= LEAST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The voltages of upstream's `power_test.c`, and what it reads back after each: the steps go down, and what is
    /// outside of the limits is the nearer one.
    #[test]
    fn charges_up_to_the_voltage_that_upstream_does() {
        let voltages = [
            (4208, 4208),
            (4016, 4016),
            (3841, 3840),
            (3900, 3888),
            (4200, 4192),
            (3808, 3840),
            (1000, 3840),
            (4240, 4208),
            (8105, 4208),
        ];
        for (asked, given) in voltages {
            let register = Change::charge_up_to(asked).over(0b10);
            assert_eq!((u16::from(register >> 2) * 16 + 3840, register & 0b11), (given, 0b10), "for {asked} mV");
        }
    }
}
