// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

/// How a serial port talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// In baud.
    pub speed: u32,
    /// From 6 to 9, without the one of the parity. Of nine, the ninth is sent as zero and not heard, as upstream does it.
    pub bits: u8,
    pub parity: Parity,
    pub stop: Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parity {
    None,
    Even,
    Odd,
}

/// How long the line rests after each byte, in bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Half,
    One,
    OneAndHalf,
    Two,
}

/// The port cannot do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    Speed,
    Format,
}

/// What goes into the port, as numbers of its fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registers {
    /// PRESC
    pub prescaler: u8,
    /// BRR
    pub divider: u32,
    /// M1 and M0
    pub length: u8,
    /// STOP
    pub stop: u8,
    pub parity: Parity,
    /// The bits of a byte that came which are data. What is above them is the parity.
    pub mask: u8,
    /// What it really is, in baud. A clock can only be divided by whole numbers.
    pub speed: u32,
}

/// By what the clock can be divided on its way to the port.
const PRESCALERS: [u32; 12] = [1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256];

impl Line {
    pub const SPEEDS: RangeInclusive<u32> = 100..=4_000_000;

    /// Eight bits, no parity and one stop bit, which is what most of what one plugs in speaks.
    pub const fn at(speed: u32) -> Self {
        Self { speed, bits: 8, parity: Parity::None, stop: Stop::One }
    }

    /// For USART1, which looks at each bit sixteen times.
    pub fn for_usart(self, clock: u32) -> Result<Registers, Unfit> {
        self.registers(clock, 1, 16..=0xffff)
    }

    /// For LPUART1, which counts in parts of 256. It has no stop bits with a half.
    pub fn for_low_power(self, clock: u32) -> Result<Registers, Unfit> {
        if matches!(self.stop, Stop::Half | Stop::OneAndHalf) {
            return Err(Unfit::Format);
        }
        self.registers(clock, 256, 0x300..=0xf_ffff)
    }

    fn registers(self, clock: u32, parts: u32, dividers: RangeInclusive<u32>) -> Result<Registers, Unfit> {
        let length = match self.bits.saturating_add(u8::from(self.parity != Parity::None)) {
            7 => 0b10,
            8 => 0b00,
            9 => 0b01,
            _ => return Err(Unfit::Format),
        };
        if !Self::SPEEDS.contains(&self.speed) {
            return Err(Unfit::Speed);
        }
        let beats = u64::from(clock) * u64::from(parts);
        for (prescaler, by) in PRESCALERS.into_iter().enumerate() {
            let divider = rounded(beats, u64::from(by) * u64::from(self.speed));
            if dividers.contains(&divider) {
                return Ok(Registers {
                    prescaler: prescaler as u8,
                    divider,
                    length,
                    stop: match self.stop {
                        Stop::One => 0b00,
                        Stop::Half => 0b01,
                        Stop::Two => 0b10,
                        Stop::OneAndHalf => 0b11,
                    },
                    parity: self.parity,
                    mask: 0xff_u8.checked_shr(8 - u32::from(self.bits.min(8))).unwrap_or(0),
                    speed: rounded(beats, u64::from(by) * u64::from(divider)),
                });
            }
        }
        Err(Unfit::Speed)
    }
}

fn rounded(over: u64, under: u64) -> u32 {
    ((over + under / 2) / under).try_into().unwrap_or(u32::MAX)
}
