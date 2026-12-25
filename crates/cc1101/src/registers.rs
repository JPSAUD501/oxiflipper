// SPDX-License-Identifier: GPL-3.0-only

//! What can be written to the chip, and what it says of itself. The names and the numbers are those of the data sheet.

/// A setting. The number is its address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Register {
    Iocfg2,
    Iocfg1,
    Iocfg0,
    Fifothr,
    Sync1,
    Sync0,
    Pktlen,
    Pktctrl1,
    Pktctrl0,
    Addr,
    Channr,
    Fsctrl1,
    Fsctrl0,
    Freq2,
    Freq1,
    Freq0,
    Mdmcfg4,
    Mdmcfg3,
    Mdmcfg2,
    Mdmcfg1,
    Mdmcfg0,
    Deviatn,
    Mcsm2,
    Mcsm1,
    Mcsm0,
    Foccfg,
    Bscfg,
    Agcctrl2,
    Agcctrl1,
    Agcctrl0,
    Worevt1,
    Worevt0,
    Worctrl,
    Frend1,
    Frend0,
    Fscal3,
    Fscal2,
    Fscal1,
    Fscal0,
    Rcctrl1,
    Rcctrl0,
    Fstest,
    Ptest,
    Agctest,
    Test2,
    Test1,
    Test0,
}

const COUNT: usize = Register::Test0 as usize + 1;

impl Register {
    #[rustfmt::skip]
    const ALL: [Self; COUNT] = [
        Self::Iocfg2, Self::Iocfg1, Self::Iocfg0, Self::Fifothr, Self::Sync1, Self::Sync0, Self::Pktlen,
        Self::Pktctrl1, Self::Pktctrl0, Self::Addr, Self::Channr, Self::Fsctrl1, Self::Fsctrl0, Self::Freq2,
        Self::Freq1, Self::Freq0, Self::Mdmcfg4, Self::Mdmcfg3, Self::Mdmcfg2, Self::Mdmcfg1, Self::Mdmcfg0,
        Self::Deviatn, Self::Mcsm2, Self::Mcsm1, Self::Mcsm0, Self::Foccfg, Self::Bscfg, Self::Agcctrl2,
        Self::Agcctrl1, Self::Agcctrl0, Self::Worevt1, Self::Worevt0, Self::Worctrl, Self::Frend1, Self::Frend0,
        Self::Fscal3, Self::Fscal2, Self::Fscal1, Self::Fscal0, Self::Rcctrl1, Self::Rcctrl0, Self::Fstest,
        Self::Ptest, Self::Agctest, Self::Test2, Self::Test1, Self::Test0,
    ];

    pub fn at(address: u8) -> Option<Self> {
        Self::ALL.get(usize::from(address)).copied()
    }
}

/// An order of one byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Strobe {
    Reset = 0x30,
    Calibrate = 0x33,
    Receive = 0x34,
    Send = 0x35,
    Idle = 0x36,
    Sleep = 0x39,
    FlushReceived = 0x3A,
    FlushSent = 0x3B,
}

/// What the chip says of itself. It shares its addresses with the orders, and the burst bit tells them apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Status {
    Part = 0x30,
    Version = 0x31,
    Quality = 0x33,
    Strength = 0x34,
    State = 0x35,
    Received = 0x3B,
}

/// What the chip is doing, from MARCSTATE. The byte that comes back with each transfer has a state too, but it calls
/// some of the ways into a calibration "idle" (table 23), so whoever waits on it can go on too early.
///
/// Asleep is not here: to ask is to wake it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Idle,
    Calibrating,
    Settling,
    Receiving,
    /// More came than fits, and nothing else comes until it is flushed.
    Overflow,
    ReadyToSend,
    Sending,
    /// It had nothing more to send in the middle of a packet.
    Underflow,
}

impl State {
    /// `None` for a number that the data sheet does not have. A read in the middle of a change can give one (errata,
    /// "SPI Read Synchronization Issue").
    pub(crate) const fn read(byte: u8) -> Option<Self> {
        match byte & 0x1F {
            1 => Some(Self::Idle),
            3..=8 | 12 => Some(Self::Calibrating),
            9..=11 | 16 | 21 => Some(Self::Settling),
            13..=15 => Some(Self::Receiving),
            17 => Some(Self::Overflow),
            18 => Some(Self::ReadyToSend),
            19 | 20 => Some(Self::Sending),
            22 => Some(Self::Underflow),
            _ => None,
        }
    }
}

/// What a pin of the chip does, for the registers of the three of them.
pub(crate) mod pin {
    pub const LOW: u8 = 0x2F;
    /// The one above, with the bit that turns it around.
    pub const HIGH: u8 = 0x6F;
    /// The chip lets go of it.
    pub const OPEN: u8 = 0x2E;
}

/// All the settings at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Registers([u8; COUNT]);

impl Registers {
    /// What a reset leaves.
    #[rustfmt::skip]
    pub const RESET: Self = Self([
        0x29, 0x2E, 0x3F, 0x07, 0xD3, 0x91, 0xFF, 0x04, 0x45, 0x00, 0x00, 0x0F, 0x00, 0x1E, 0xC4, 0xEC,
        0x8C, 0x22, 0x02, 0x22, 0xF8, 0x47, 0x07, 0x30, 0x04, 0x36, 0x6C, 0x03, 0x40, 0x91, 0x87, 0x6B,
        0xF8, 0x56, 0x10, 0xA9, 0x0A, 0x20, 0x0D, 0x41, 0x00, 0x59, 0x7F, 0x3F, 0x88, 0x31, 0x0B,
    ]);

    pub const fn get(&self, register: Register) -> u8 {
        self.0[register as usize]
    }

    pub const fn with(mut self, register: Register, value: u8) -> Self {
        self.0[register as usize] = value;
        self
    }

    pub(crate) const fn with_all(mut self, settings: &[(Register, u8)]) -> Self {
        let mut index = 0;
        while index < settings.len() {
            self = self.with(settings[index].0, settings[index].1);
            index += 1;
        }
        self
    }

    /// Only what a reset does not leave as it has to be.
    pub(crate) fn changes(&self) -> impl Iterator<Item = (Register, u8)> {
        Register::ALL
            .into_iter()
            .map(|register| (register, self.get(register)))
            .filter(|(register, value)| *value != Self::RESET.get(*register))
    }
}
