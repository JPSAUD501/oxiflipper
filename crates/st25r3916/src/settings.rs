// SPDX-License-Identifier: GPL-3.0-only

//! How the chip is set for each thing that it does. The values are the ones that Momentum's driver leaves in it, which
//! were found out on real devices. Each one that is not says so.

use embedded_hal::spi::SpiDevice;
use oxiflipper_nfc::Technology;

use crate::Fault;
use crate::bus::Bus;
use crate::registers::{Register, passive_target};

/// All that differs from one technology to the other, whole, so that nothing stays behind from the one before.
pub(crate) struct Settings {
    /// From [`Register::Mode`]: the mode, the bit rate, and the ones for type A and B, where zeros are what both want.
    mode: [u8; 5],
    /// From [`Register::StreamMode`]: that one, the auxiliary settings, and the receiver.
    receiver: [u8; 6],
    correlator: [u8; 2],
    overshoot: [u8; 4],
    /// How much of the field is left when a bit is sent by making it weaker, or how strong a card answers.
    driver: u8,
}

/// The chip is a card of type A, or only looks for a field.
pub(crate) const CARD_MODE: u8 = 0x88;

/// The checksum is not the chip's to check.
const RAW: u8 = 0x80;

/// As a card, it stays as Momentum has it: the data sheet does not say whether the chip needs the checksum for the
/// questions that it answers by itself. The driver does not look at what the chip thinks of it.
const NOT_RAW: u8 = 0x00;

impl Settings {
    pub const fn reader(technology: Technology) -> Self {
        match technology {
            Technology::A => Self {
                mode: [0x08, 0, 0, 0, 0],
                receiver: [0, RAW, 0x08, 0x2D, 0, 0],
                correlator: [0x51, 0],
                overshoot: [0x40, 0x03, 0x40, 0x03],
                driver: 0x70,
            },
            Technology::B => Self {
                mode: [0x14, 0, 0, 0, 0],
                receiver: [0, RAW, 0x04, 0x3F, 0, 0],
                correlator: [0x1B, 0],
                overshoot: [0; 4],
                driver: 0x50,
            },
            Technology::F => Self {
                mode: [0x1C, 0x11, 0, 0, 0],
                receiver: [0, RAW, 0x13, 0x2C, 0, 0],
                correlator: [0x58, 0],
                overshoot: [0; 4],
                driver: 0x50,
            },
            // The chip sends pauses and hears pulses, and knows nothing of what they say.
            Technology::V => Self {
                mode: [0x70, 0, 0, 0, 0],
                receiver: [0x38, RAW, 0x13, 0x2D, 0, 0],
                correlator: [0x13, 0x01],
                overshoot: [0; 4],
                driver: 0x70,
            },
        }
    }

    pub const fn card_a(has_seven: bool) -> Self {
        Self {
            mode: [CARD_MODE, 0, 0, 0, 0],
            receiver: [0, NOT_RAW | (has_seven as u8) << 4, 0x08, 0x2D, 0, 0],
            correlator: [0x51, 0],
            overshoot: [0; 4],
            driver: 0x70,
        }
    }

    pub const CARD_F: Self = Self {
        mode: [0xA4, 0x11, 0, 0, 0],
        receiver: [0, NOT_RAW, 0x13, 0x2D, 0, 0],
        correlator: [0x54, 0],
        overshoot: [0; 4],
        driver: 0xF0,
    };

    /// The chip is a card of type A that does not answer. All it has to do is to pass on what it hears.
    pub const CARD_V: Self = Self {
        mode: [CARD_MODE, 0, 0, 0, 0],
        receiver: [0, NOT_RAW, 0x13, 0x2D, 0, 0],
        correlator: [0x13, 0x01],
        overshoot: [0; 4],
        driver: 0x70,
    };

    /// The oscillator has to run.
    pub fn apply(&self, bus: &mut Bus<impl SpiDevice>) -> Result<(), Fault> {
        bus.write(Register::Mode, &self.mode)?;
        bus.write(Register::StreamMode, &self.receiver)?;
        bus.write(Register::Driver, &[self.driver])?;
        bus.write(Register::Correlator, &self.correlator)?;
        bus.write(Register::Overshoot, &self.overshoot)
    }
}

/// What stays the same whatever the chip does, and does not need the oscillator.
pub(crate) fn prepare(bus: &mut Bus<impl SpiDevice>) -> Result<(), Fault> {
    bus.write(Register::PassiveTarget, &[passive_target::SOONER])?;
    bus.write(Register::AntennaTuning, &[0x82, 0x82])?;
    // The driver of the field at its strongest. As a card, the field is pulled down as far as the chip can. A field is
    // there from 105 mV, and gone below 75.
    bus.write(Register::Driver, &[0x70, 0x0F, 0x11, 0x00])?;
    // An answer is heard also when its first four bits are wrong, as they are when cards collide there.
    bus.write(Register::NoiseSuppression, &[0x40])?;
    // The driver itself switches the field on, once, and keeps the time before the first question.
    bus.write(Register::FieldOnGuard, &[0])?;
    // As a card, both the chip and the board load the field.
    bus.write(Register::Modulation, &[0x30])?;
    bus.write(Register::DriverTiming, &[0x80])
}
