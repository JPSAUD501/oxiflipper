// SPDX-License-Identifier: GPL-3.0-only

//! The sensors of Aosong: the DHT on one wire, and the AM2320, the DHT20 and the AHT10 on I2C.

use crate::checksum::{crc8, modbus};
use crate::machine::{Machine, read, wait, word, write};
use crate::{MOST_PULSES, Next, Reading, Step, Trouble};

/// Two numbers of 16 bits in tenths, the humidity first. A negative temperature has the highest bit set, and the rest is
/// how far below zero. Some copies send it as every computer has it, and then the next two bits are set as well, which
/// no real temperature does.
fn words(bytes: &[u8]) -> Reading {
    let (humidity, temperature) = (word(bytes, 0), word(bytes, 2));
    let tenths = match temperature {
        0..0x8000 => f32::from(temperature),
        0x8000..0xA000 => -f32::from(temperature & 0x7FFF),
        _ => f32::from(temperature as i16),
    };
    Reading::with_humidity(tenths / 10.0, f32::from(humidity) / 10.0)
}

/// The sensors on one wire, by how they write their numbers.
#[derive(Clone, Copy, Debug)]
pub enum Dht {
    /// The DHT11 and the DHT12: whole numbers, each with its tenths after it.
    Tenths,
    /// The others.
    Words,
}

impl Machine for Dht {
    fn measure(&mut self, _: bool) -> Next {
        // A DHT11 needs 18 ms to notice, and the others 1 ms.
        Next::Do(Step::Listen { low_ms: 19 })
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        let (numbers, sum) = bytes.split_at(4);
        if numbers.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte)) != sum[0] {
            return Next::Trouble(Trouble::Damaged);
        }
        Next::Reading(match self {
            Self::Tenths => {
                let tenths = |whole: u8, tenths: u8| f32::from(whole) + f32::from(tenths) / 10.0;
                let warmth = tenths(numbers[2], numbers[3] & 0x7F);
                let temperature = if numbers[3] & 0x80 == 0 { warmth } else { -warmth };
                // Unitemp leaves the tenths of the humidity out, which a DHT12 has.
                Reading::with_humidity(temperature, tenths(numbers[0], numbers[1]))
            }
            Self::Words => words(numbers),
        })
    }
}

/// The five bytes of a DHT. A bit is 50 us low, and then high for about 26 us when it is a 0, or 70 us when it is a 1.
/// What is asked is only which one is longer, so a clock that is a little off does no harm.
pub fn pulses_to_bytes(pulses: &[u16]) -> Result<[u8; 5], Trouble> {
    if pulses.is_empty() {
        return Err(Trouble::NoAnswer);
    }
    let bits = pulses.get(2..MOST_PULSES).ok_or(Trouble::Damaged)?;
    let mut bytes = [0; 5];
    for (at, [low, high]) in bits.as_chunks().0.iter().enumerate() {
        bytes[at / 8] |= u8::from(high > low) << (7 - at % 8);
    }
    Ok(bytes)
}

/// The AM2320 on I2C.
#[derive(Clone, Debug, Default)]
pub struct Am2320 {
    last: Am2320Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Am2320Step {
    #[default]
    Woken,
    Awake,
    Asked,
    Measured,
    Read,
}

impl Machine for Am2320 {
    fn measure(&mut self, _: bool) -> Next {
        // It sleeps so as not to warm itself, and the first call wakes it. It does not answer that one.
        self.last = Am2320Step::Woken;
        read(0)
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Am2320Step::Woken => {
                self.last = Am2320Step::Awake;
                wait(1)
            }
            Am2320Step::Awake => {
                self.last = Am2320Step::Asked;
                // Read registers, from the first, four of them.
                write([0x03, 0x00, 0x04])
            }
            Am2320Step::Asked => {
                self.last = Am2320Step::Measured;
                wait(2)
            }
            Am2320Step::Measured => {
                self.last = Am2320Step::Read;
                read(8)
            }
            Am2320Step::Read if modbus(&bytes[..6]).to_le_bytes() != bytes[6..] => Next::Trouble(Trouble::Damaged),
            Am2320Step::Read => Next::Reading(words(&bytes[2..6])),
        }
    }

    fn refused(&mut self) -> Next {
        match self.last {
            Am2320Step::Woken => self.reply(&[]),
            _ => Next::Trouble(Trouble::NoAnswer),
        }
    }
}

/// The DHT20, with the names AM2108 and AHT20, and its older sibling AHT10.
#[derive(Clone, Debug)]
pub struct Aht {
    is_new: bool,
    last: AhtStep,
    tries: u8,
}

/// Three registers that a new one has to have written back as they are, when it says that it is not ready. Nobody says
/// what is in them. The way is from Aosong's own program, and Unitemp has it too.
#[derive(Clone, Copy, Debug)]
enum Register {
    First,
    Second,
    Third,
}

impl Register {
    const fn number(self) -> u8 {
        match self {
            Self::First => 0x1B,
            Self::Second => 0x1C,
            Self::Third => 0x1E,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum AhtStep {
    Status,
    RegisterAsked(Register),
    RegisterReady(Register),
    RegisterRead(Register),
    RegisterKept(Register, [u8; 2]),
    RegisterWritten(Register),
    Prepared,
    Started,
    Asked,
    Measured,
    Read,
}

impl Aht {
    /// Its status is working and calibrated.
    const READY: u8 = 0x18;
    /// Set in the status while it measures.
    const IS_BUSY: u8 = 0x80;

    pub const fn new(is_new: bool) -> Self {
        Self { is_new, last: AhtStep::Status, tries: 0 }
    }

    fn register(&mut self, register: Register) -> Next {
        self.last = AhtStep::RegisterAsked(register);
        write([register.number(), 0, 0])
    }

    fn prepare(&mut self) -> Next {
        self.last = AhtStep::Prepared;
        write([if self.is_new { 0xBE } else { 0xE1 }, 0x08, 0x00])
    }

    fn values(&mut self) -> Next {
        self.last = AhtStep::Read;
        read(7)
    }

    fn found(&mut self, bytes: &[u8]) -> Next {
        if bytes[0] & Self::IS_BUSY != 0 {
            self.tries += 1;
            if self.tries > 10 {
                return Next::Trouble(Trouble::TooSlow);
            }
            self.last = AhtStep::Measured;
            return wait(10);
        }
        // By its datasheet an AHT10 has no checksum, and then nobody holds the line down for the seventh byte. Unitemp
        // asks for one from both.
        let has_none = !self.is_new && bytes[6] == 0xFF;
        if !has_none && crc8(&bytes[..6], 0xFF) != bytes[6] {
            return Next::Trouble(Trouble::Damaged);
        }
        // 20 bits each, and they share a byte.
        let bits = |at: usize| u32::from_be_bytes([0, bytes[at], bytes[at + 1], bytes[at + 2]]);
        let share = |bits: u32| bits as f32 / (1 << 20) as f32;
        Next::Reading(Reading::with_humidity(share(bits(3) & 0xF_FFFF) * 200.0 - 50.0, share(bits(1) >> 4) * 100.0))
    }
}

impl Machine for Aht {
    fn measure(&mut self, is_started: bool) -> Next {
        self.tries = 0;
        if is_started {
            self.last = AhtStep::Asked;
            write([0xAC, 0x33, 0x00])
        } else {
            self.last = AhtStep::Status;
            read(1)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            AhtStep::Status if self.is_new && bytes[0] & Self::READY != Self::READY => self.register(Register::First),
            AhtStep::Status => self.prepare(),
            AhtStep::RegisterAsked(register) => {
                self.last = AhtStep::RegisterReady(register);
                wait(5)
            }
            AhtStep::RegisterReady(register) => {
                self.last = AhtStep::RegisterRead(register);
                read(3)
            }
            AhtStep::RegisterRead(register) => {
                self.last = AhtStep::RegisterKept(register, [bytes[1], bytes[2]]);
                wait(10)
            }
            AhtStep::RegisterKept(register, [first, second]) => {
                self.last = AhtStep::RegisterWritten(register);
                write([0xB0 | register.number(), first, second])
            }
            AhtStep::RegisterWritten(Register::First) => self.register(Register::Second),
            AhtStep::RegisterWritten(Register::Second) => self.register(Register::Third),
            AhtStep::RegisterWritten(Register::Third) => self.prepare(),
            AhtStep::Prepared => {
                self.last = AhtStep::Started;
                wait(10)
            }
            AhtStep::Started => self.measure(true),
            AhtStep::Asked => {
                self.last = AhtStep::Measured;
                wait(80)
            }
            AhtStep::Measured => self.values(),
            AhtStep::Read => self.found(bytes),
        }
    }
}
