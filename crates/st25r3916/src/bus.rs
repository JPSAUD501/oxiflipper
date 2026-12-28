// SPDX-License-Identifier: GPL-3.0-only

use embedded_hal::spi::{Operation, SpiDevice};

use crate::Fault;
use crate::registers::{Command, Interrupts, Register, SECOND_SPACE, fifo};

/// The first byte of a transfer says what it is.
const READ: u8 = 0x40;
const TO_FIFO: u8 = 0x80;
const FROM_FIFO: u8 = 0x9F;
/// What the chip says as a card by itself: the part of type A, which is at the start, and the one of FeliCa.
const TO_MEMORY_A: u8 = 0xA0;
const TO_MEMORY_F: u8 = 0xA8;
const TO_SECOND_SPACE: u8 = 0xFB;
const TO_TEST_REGISTERS: u8 = 0xFC;

/// The top five bits of [`Register::Identity`]. The others are the revision.
const IDENTITY: u8 = 0b00101;

pub(crate) struct Bus<S>(S);

/// What waits in the FIFO to be read, as the two registers have it: it goes from hand to hand while a reader waits.
#[derive(Clone, Copy)]
pub(crate) struct Waiting {
    low: u8,
    high: u8,
}

impl Waiting {
    const fn new([low, high]: [u8; 2]) -> Self {
        Self { low, high }
    }

    pub const fn bytes(self) -> usize {
        ((self.high >> 6) as usize) << 8 | self.low as usize
    }

    /// The last byte can have fewer than eight.
    pub const fn bits(self) -> usize {
        let missing = match self.high >> 1 & 7 {
            0 => 0,
            last => 8 - last as usize,
        };
        (self.bytes() * 8).saturating_sub(missing)
    }

    /// Something did not fit, or was not there in time.
    pub const fn is_broken(self) -> bool {
        self.high & (fifo::OVERFLOW | fifo::UNDERFLOW) != 0
    }
}

impl<S: SpiDevice> Bus<S> {
    pub const fn new(spi: S) -> Self {
        Self(spi)
    }

    /// This register and the ones after it.
    pub fn write(&mut self, first: Register, values: &[u8]) -> Result<(), Fault> {
        let address = first as u8;
        if address & SECOND_SPACE == 0 {
            self.send(&[address], values)
        } else {
            self.send(&[TO_SECOND_SPACE, address & !SECOND_SPACE], values)
        }
    }

    /// This register and the ones after it. Nothing of the second space has to be read.
    pub fn read<const COUNT: usize>(&mut self, first: Register) -> Result<[u8; COUNT], Fault> {
        let mut values = [0; COUNT];
        self.receive(READ | first as u8, &mut values)?;
        Ok(values)
    }

    /// Whether the chip is there. It says so in any state.
    pub fn identify(&mut self) -> Result<(), Fault> {
        let [identity] = self.read(Register::Identity)?;
        if identity >> 3 == IDENTITY { Ok(()) } else { Err(Fault::WrongChip) }
    }

    pub fn command(&mut self, command: Command) -> Result<(), Fault> {
        self.0.write(&[command as u8]).map_err(|_| Fault::Bus)
    }

    /// What happened since the last time. The chip forgets it, and lets the line go. The registers of the FIFO come right
    /// after these, and a card has no time to ask for them on their own.
    pub fn interrupts(&mut self) -> Result<(Interrupts, Waiting), Fault> {
        let [a, b, c, d, low, high] = self.read(Register::Interrupts)?;
        let happened = u32::from_le_bytes([a, b, c, d]);
        // All of them at once is what a line says that nobody drives.
        if happened == u32::MAX {
            self.identify()?;
        }
        Ok((Interrupts(happened), Waiting::new([low, high])))
    }

    /// Only these pull the line. The others are still told together with one that does.
    pub fn listen_for(&mut self, interrupts: Interrupts) -> Result<(), Fault> {
        self.write(Register::InterruptMasks, &(!interrupts.0).to_le_bytes())
    }

    pub fn waiting(&mut self) -> Result<Waiting, Fault> {
        self.read(Register::FifoStatus).map(Waiting::new)
    }

    pub fn load_fifo(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        self.send(&[TO_FIFO], bytes)
    }

    pub fn read_fifo(&mut self, bytes: &mut [u8]) -> Result<(), Fault> {
        self.receive(FROM_FIFO, bytes)
    }

    /// How much of the FIFO goes out. The bits after the last whole byte have no parity.
    pub fn set_length(&mut self, bits: usize) -> Result<(), Fault> {
        self.write(Register::TransmittedBits, &(bits as u16).to_be_bytes())
    }

    pub fn load_memory_a(&mut self, bytes: &[u8; 15]) -> Result<(), Fault> {
        self.send(&[TO_MEMORY_A], bytes)
    }

    pub fn load_memory_f(&mut self, bytes: &[u8; 21]) -> Result<(), Fault> {
        self.send(&[TO_MEMORY_F], bytes)
    }

    /// The data sheet wants this after power comes and after each [`Command::SetDefault`]. Without it, the chip turns
    /// itself off for being too hot before it is.
    pub fn allow_full_heat(&mut self) -> Result<(), Fault> {
        self.send(&[TO_TEST_REGISTERS, 0x04], &[0x10])
    }

    /// The field, the oscillator and the receiver are off after this.
    pub fn rest(&mut self) -> Result<(), Fault> {
        // Each one is tried, whatever came of the one before.
        let stopped = self.command(Command::Stop);
        self.write(Register::Operation, &[0])?;
        self.listen_for(Interrupts::NONE)?;
        stopped
    }

    fn send(&mut self, start: &[u8], bytes: &[u8]) -> Result<(), Fault> {
        self.0.transaction(&mut [Operation::Write(start), Operation::Write(bytes)]).map_err(|_| Fault::Bus)
    }

    fn receive(&mut self, start: u8, bytes: &mut [u8]) -> Result<(), Fault> {
        self.0.transaction(&mut [Operation::Write(&[start]), Operation::Read(bytes)]).map_err(|_| Fault::Bus)
    }
}
