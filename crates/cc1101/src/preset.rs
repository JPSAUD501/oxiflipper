// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use crate::LONGEST_PACKET;
use crate::registers::Register::{self, *};
use crate::registers::{Registers, pin};

/// The signal goes through the data pin as it is, high or low, and the chip knows nothing of bits. It is how upstream
/// reads and sends everything but its chat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direct {}

/// The chip finds, checks and builds packets, and they go through its memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Packets {}

/// How the chip hears and sends: everything but the frequency.
///
/// Some settings are not a matter of the signal but of how the chip is wired, and a preset has no say in them. Whatever
/// it brings, the pin that is shared with the bus stays open while the chip is not spoken to, the lines of the bus do not
/// start the radio, the crystal stops in sleep, and nothing is sent because something was received.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Preset<M> {
    settings: Settings,
    mode: PhantomData<M>,
}

/// A preset without what it is for, so that the device has the code for both once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Settings {
    pub registers: Registers,
    /// As the preset has it. What the chip gets depends on the band.
    pub power: [u8; 8],
}

impl Settings {
    /// What the chip does with them, and not what somebody says that they are for.
    pub const fn are_for_packets(&self) -> bool {
        self.registers.get(Pktctrl0) & FORMAT == 0
    }

    /// How far the middle of the signal is from where the chip is tuned, in the steps of the frequency word. A channel
    /// moves it, and so does an offset.
    pub const fn shift(&self) -> i32 {
        let spacing = (256 + self.registers.get(Mdmcfg0) as i32) << (self.registers.get(Mdmcfg1) & 0b11);
        let channel = (self.registers.get(Channr) as i32 * spacing) >> 2;
        let offset = self.registers.get(Fsctrl0) as i8 as i32 * 4;
        channel + offset
    }
}

/// Why a preset from a file cannot be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    /// It ends before the eight bytes of the power.
    Short,
    /// It writes where there is no setting. Upstream sends any address on, and some of them are orders, such as the one
    /// that starts to send.
    Address(u8),
    /// It asks the chip for packets, and a signal needs the data pin.
    Packets,
    /// It has the signal go through the data pin, and a packet needs the memory of the chip.
    Signal,
    /// A level that the data sheet forbids, 0x61 to 0x6F.
    Power(u8),
}

/// Upstream lets go of the data pin after every reset, before the preset.
const START: Registers = Registers::RESET.with(Iocfg0, pin::OPEN);

/// PKTCTRL0: where the data comes from and goes to.
const FORMAT: u8 = 0b0011_0000;
const ASYNCHRONOUS: u8 = 0b0011_0000;
const SYNCHRONOUS: u8 = 0b0001_0000;
/// PKTCTRL0: the first byte of a packet says how long it is.
const LENGTH: u8 = 0b0000_0011;
const VARIABLE: u8 = 0b0000_0001;
/// PKTCTRL1: the strength and the quality come after each packet.
const APPEND: u8 = 0b0000_0100;

const fn wired(registers: Registers) -> Registers {
    registers
        .with(Iocfg2, Registers::RESET.get(Iocfg2))
        .with(Iocfg1, pin::OPEN)
        .with(Mcsm1, registers.get(Mcsm1) & 0b0011_0000)
        .with(Mcsm0, registers.get(Mcsm0) & 0b0011_1100)
}

impl Preset<Direct> {
    /// The eight bytes are levels of power. With OOK the first is for a 0 and the second for a 1, and with the others
    /// only the first counts.
    const fn direct(registers: Registers, power: [u8; 8]) -> Self {
        let control = registers.get(Pktctrl0);
        let registers = match control & FORMAT {
            SYNCHRONOUS | ASYNCHRONOUS => registers,
            _ => registers.with(Pktctrl0, control & !FORMAT | ASYNCHRONOUS),
        };
        Self { settings: Settings { registers: wired(registers), power }, mode: PhantomData }
    }

    /// From a file: pairs of an address and a value, a pair whose address is 0, and the power. What comes after is left
    /// alone, as upstream does.
    pub fn read(bytes: &[u8]) -> Result<Self, Problem> {
        let (registers, power) = read(bytes)?;
        match registers.get(Pktctrl0) & FORMAT {
            SYNCHRONOUS | ASYNCHRONOUS => Ok(Self::direct(registers, power)),
            _ => Err(Problem::Packets),
        }
    }
}

fn read(bytes: &[u8]) -> Result<(Registers, [u8; 8]), Problem> {
    let mut registers = START;
    let mut rest = bytes;
    loop {
        rest = match *rest {
            [0, _, ref rest @ ..] => {
                let power: [u8; 8] = *rest.first_chunk().ok_or(Problem::Short)?;
                return match power.iter().find(|level| forbidden(**level)) {
                    Some(level) => Err(Problem::Power(*level)),
                    None => Ok((registers, power)),
                };
            }
            [address, value, ref rest @ ..] => {
                registers = registers.with(Register::at(address).ok_or(Problem::Address(address))?, value);
                rest
            }
            _ => return Err(Problem::Short),
        };
    }
}

const fn forbidden(level: u8) -> bool {
    matches!(level, 0x61..=0x6F)
}

impl Preset<Packets> {
    /// Each packet says how long it is, and none is longer than what the memory of the chip holds with all that comes
    /// with it. The errata has the number: with longer ones the chip can stay deaf without saying so.
    const fn packets(registers: Registers, power: [u8; 8]) -> Self {
        let registers = registers
            .with(Pktctrl0, registers.get(Pktctrl0) & !(FORMAT | LENGTH) | VARIABLE)
            .with(Pktctrl1, registers.get(Pktctrl1) | APPEND)
            .with(Pktlen, LONGEST_PACKET as u8);
        Self { settings: Settings { registers: wired(registers), power }, mode: PhantomData }
    }

    /// From a file, as for a signal. How long a packet can be stays as it is here, whatever the file says.
    pub fn read(bytes: &[u8]) -> Result<Self, Problem> {
        let (registers, power) = read(bytes)?;
        match registers.get(Pktctrl0) & FORMAT {
            0 => Ok(Self::packets(registers, power)),
            _ => Err(Problem::Signal),
        }
    }
}

impl<M> Preset<M> {
    pub(crate) const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// What it writes over a reset, as addresses and values, for whoever looks for a fault in it.
    pub fn changes(&self) -> impl Iterator<Item = (u8, u8)> {
        self.settings.registers.changes().map(|(register, value)| (register as u8, value))
    }

    pub const fn power(&self) -> &[u8; 8] {
        &self.settings.power
    }
}

/// The strongest: 10 dBm at 315 and 433 MHz, 11 or 12 at 868 and 915.
const FULL: u8 = 0xC0;
const FOR_OOK: [u8; 8] = [0, FULL, 0, 0, 0, 0, 0, 0];
const FOR_FSK: [u8; 8] = [FULL, 0, 0, 0, 0, 0, 0, 0];

/// What the two of OOK share. Data rates do not matter much here: the chip samples the pin eight times per symbol.
const OOK: Registers = START.with_all(&[
    (Iocfg0, 0x0D),
    (Pktctrl0, 0x32),
    (Fsctrl1, 0x06),
    (Mdmcfg0, 0x00),
    (Mdmcfg1, 0x00),
    (Mdmcfg2, 0x30),
    (Mdmcfg3, 0x32),
    (Mcsm0, 0x18),
    (Foccfg, 0x18),
    (Agcctrl1, 0x00),
    (Worctrl, 0xFB),
    (Frend0, 0x11),
    (Frend1, 0xB6),
]);

/// What the two of 2-FSK share. They differ in how far a bit moves the frequency.
const FSK: Registers = START.with_all(&[
    (Iocfg0, 0x0D),
    (Fsctrl1, 0x06),
    (Pktctrl0, 0x32),
    (Pktctrl1, 0x04),
    (Mdmcfg0, 0x00),
    (Mdmcfg1, 0x02),
    (Mdmcfg2, 0x04),
    (Mdmcfg3, 0x83),
    (Mdmcfg4, 0x67),
    (Mcsm0, 0x18),
    (Foccfg, 0x16),
    (Agcctrl0, 0x91),
    (Agcctrl1, 0x00),
    (Agcctrl2, 0x07),
    (Worctrl, 0xFB),
    (Frend0, 0x10),
    (Frend1, 0x56),
]);

/// What the frequency analyzer listens with. Upstream leaves the chip looking for packets there. Here the signal goes to
/// no pin, and the chip never stops for a packet that it thinks it heard.
const SCAN: Registers =
    START.with_all(&[(Iocfg0, pin::LOW), (Mdmcfg3, 0x7F), (Agcctrl2, 0x07), (Agcctrl1, 0x08), (Agcctrl0, 0x30)]);

/// The values are upstream's (`lib/subghz/devices/cc1101_configs.c`), and so are the names.
impl Preset<Direct> {
    /// OOK, with a filter of 270 kHz.
    pub const AM270: Self =
        Self::direct(OOK.with_all(&[(Fifothr, 0x47), (Mdmcfg4, 0x67), (Agcctrl0, 0x40), (Agcctrl2, 0x03)]), FOR_OOK);
    /// OOK, with a filter of 650 kHz.
    pub const AM650: Self =
        Self::direct(OOK.with_all(&[(Fifothr, 0x07), (Mdmcfg4, 0x17), (Agcctrl0, 0x91), (Agcctrl2, 0x07)]), FOR_OOK);
    /// 2-FSK, 2.38 kHz to each side.
    pub const FM238: Self = Self::direct(FSK.with(Deviatn, 0x04), FOR_FSK);
    /// 2-FSK, 47.6 kHz to each side.
    pub const FM476: Self = Self::direct(FSK.with(Deviatn, 0x47), FOR_FSK);
    /// To find where a signal is: a filter of 650 kHz.
    pub const SCAN_WIDE: Self = Self::direct(SCAN.with(Mdmcfg4, 0x17), [0; 8]);
    /// The same, with one of 58 kHz.
    pub const SCAN_NARROW: Self = Self::direct(SCAN.with(Mdmcfg4, 0xF7), [0; 8]);
}

impl Preset<Packets> {
    /// MSK at 99.97 kBaud.
    pub const MSK: Self = Self::packets(
        START.with_all(&[
            (Iocfg0, 0x06),
            (Fifothr, 0x07),
            (Sync1, 0x46),
            (Sync0, 0x4C),
            (Pktctrl0, 0x05),
            (Fsctrl0, 0x23),
            (Fsctrl1, 0x06),
            (Mdmcfg0, 0xF8),
            (Mdmcfg1, 0x22),
            (Mdmcfg2, 0x72),
            (Mdmcfg3, 0xF8),
            (Mdmcfg4, 0x5B),
            (Deviatn, 0x47),
            (Mcsm0, 0x18),
            (Foccfg, 0x16),
            (Agcctrl0, 0xB2),
            (Agcctrl1, 0x00),
            (Agcctrl2, 0xC7),
            (Frend0, 0x10),
            (Frend1, 0x56),
            (Bscfg, 0x1C),
        ]),
        FOR_FSK,
    );
    /// GFSK at 9.99 kBaud, 19 kHz to each side: what the chat speaks.
    pub const GFSK: Self = Self::packets(
        START.with_all(&[
            (Iocfg0, 0x06),
            (Fifothr, 0x47),
            (Sync1, 0x46),
            (Sync0, 0x4C),
            (Pktctrl0, 0x05),
            (Fsctrl1, 0x06),
            (Mdmcfg2, 0x12),
            (Mdmcfg3, 0x93),
            (Mdmcfg4, 0xC8),
            (Deviatn, 0x34),
            (Mcsm0, 0x18),
            (Foccfg, 0x16),
            (Agcctrl0, 0x91),
            (Agcctrl1, 0x40),
            (Agcctrl2, 0x43),
            (Worctrl, 0xFB),
        ]),
        FOR_FSK,
    );
}
