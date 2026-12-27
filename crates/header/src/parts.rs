// SPDX-License-Identifier: GPL-3.0-only

use crate::Pin;

/// Some parts of the header: its pins, and what the chip has for them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts(u32);

impl Parts {
    pub const NOTHING: Self = Self(0);

    // The first bits are the pins, in the order of their type.
    pub const CONVERTER: Self = Self(1 << 15);
    /// Makes the pulses on A7, and says when the converter looks at a pin again.
    pub const TIMER_1: Self = Self(1 << 16);
    /// Makes the pulses on A4.
    pub const LOW_POWER_TIMER_2: Self = Self(1 << 17);
    pub const SPI: Self = Self(1 << 18);
    pub const I2C: Self = Self(1 << 19);
    pub const USART: Self = Self(1 << 20);
    pub const LPUART: Self = Self(1 << 21);
    /// What tells one job of every pin that changes, in their order.
    pub const CHANGES: Self = Self(1 << 22);
    const FIRST_LINE: u8 = 23;
    /// Puts rows of pulses on a pin, with two channels of DMA.
    pub const TIMER_2: Self = Self(1 << 29);
    /// Looks again and again at the pins that have no line.
    pub const TIMER_17: Self = Self(1 << 30);

    /// The numbers of the lines that tell of an edge. The other ones are the keys'.
    pub const LINES: [u8; 6] = [0, 1, 2, 4, 7, 14];

    /// TX and RX as a serial port.
    pub const SERIAL: Self = Self::pins([Pin::Tx, Pin::Rx]).and(Self::USART);
    /// The same on C1 and C0.
    pub const LOW_POWER_SERIAL: Self = Self::pins([Pin::C1, Pin::C0]).and(Self::LPUART);

    /// What a job has only while it has the bench, because the radios use it too.
    pub const OF_THE_BENCH: Self = Self::pins([Pin::OneWire, Pin::Light])
        .and(Self::TIMER_1)
        .and(Self::TIMER_2)
        .and(Self::TIMER_17)
        .and(Self::SPI)
        .and(Self::line(2))
        .and(Self::line(14));
    /// The same with the speaker.
    pub const OF_THE_SPEAKER: Self = Self::pin(Pin::Speaker);
    /// All that whoever asks does not get here.
    pub const BROUGHT: Self = Self::OF_THE_BENCH.and(Self::OF_THE_SPEAKER);

    pub const fn pin(pin: Pin) -> Self {
        Self(1 << pin as u8)
    }

    pub const fn pins<const COUNT: usize>(pins: [Pin; COUNT]) -> Self {
        let mut all = Self::NOTHING;
        let mut place = 0;
        while place < COUNT {
            all = all.and(Self::pin(pins[place]));
            place += 1;
        }
        all
    }

    /// Nothing for a number that is a key's.
    pub const fn line(number: u8) -> Self {
        let mut place = 0;
        while place < Self::LINES.len() {
            if Self::LINES[place] == number {
                return Self(1 << (Self::FIRST_LINE + place as u8));
            }
            place += 1;
        }
        Self::NOTHING
    }

    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The ones that are in both.
    #[must_use]
    pub const fn both(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether all of the others are here.
    pub const fn has(self, others: Self) -> bool {
        self.0 & others.0 == others.0
    }

    /// Whether one of the others is here.
    pub const fn meets(self, others: Self) -> bool {
        self.0 & others.0 != 0
    }
}
