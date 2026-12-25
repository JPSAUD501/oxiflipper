// SPDX-License-Identifier: GPL-3.0-only

//! The DS18B20 and its kin, on the 1-Wire bus of Dallas.

use core::fmt;

use crate::checksum::one_wire;
use crate::machine::{Machine, wait};
use crate::{Bytes, Next, Reading, Step, Trouble};

/// The number that every chip on a 1-Wire bus has from its maker: what kind it is, six bytes of its own, and a checksum.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Address([u8; 8]);

/// What the first byte of an address says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Ds18b20,
    Ds18s20,
    Ds1822,
    /// Another chip on the bus. It is read as a DS18B20, which is right for a DS1825 and a DS28EA00, and an iButton key
    /// does not answer.
    Other,
}

impl Address {
    /// Nobody's.
    pub(crate) const NONE: Self = Self([0; 8]);

    /// None when the checksum does not fit, or there is no kind.
    pub fn new(bytes: [u8; 8]) -> Option<Self> {
        (bytes[0] != 0 && one_wire(&bytes) == 0).then_some(Self(bytes))
    }

    /// The first byte of the pair comes first, as in the file.
    pub(crate) fn from_hex(text: &str) -> Option<Self> {
        let is_whole = text.len() == 16 && text.bytes().all(|digit| digit.is_ascii_hexdigit());
        let number = u64::from_str_radix(text, 16).ok().filter(|_| is_whole)?;
        Self::new(number.to_be_bytes())
    }

    pub const fn bytes(&self) -> [u8; 8] {
        self.0
    }

    pub const fn model(&self) -> Model {
        match self.0[0] {
            0x28 => Model::Ds18b20,
            0x10 => Model::Ds18s20,
            0x22 => Model::Ds1822,
            _ => Model::Other,
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02X}"))
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// One sensor on the bus.
#[derive(Clone, Debug)]
pub struct Dallas {
    address: Address,
    last: DallasStep,
}

#[derive(Clone, Copy, Debug)]
enum DallasStep {
    ReadSettings,
    WroteSettings,
    Asked,
    Measured,
    Read,
}

impl Dallas {
    const SKIP_ADDRESS: u8 = 0xCC;
    const MATCH_ADDRESS: u8 = 0x55;
    const MEASURE: u8 = 0x44;
    const READ_MEMORY: u8 = 0xBE;
    const WRITE_MEMORY: u8 = 0x4E;
    /// Measure with 12 bits, which is a sixteenth of a degree.
    const FINEST: u8 = 0x7F;
    /// How long that takes at most.
    const TAKES_MS: u16 = 750;

    pub const fn new(address: Address) -> Self {
        Self { address, last: DallasStep::ReadSettings }
    }

    fn memory(&self) -> Next {
        let [a, b, c, d, e, f, g, h] = self.address.0;
        let write = Bytes::new([Self::MATCH_ADDRESS, a, b, c, d, e, f, g, h, Self::READ_MEMORY]);
        Next::Do(Step::OneWire { write, read: 9, is_power: false })
    }

    /// What it measured, without asking it to measure.
    pub fn read(&mut self) -> Next {
        self.last = DallasStep::Read;
        self.memory()
    }

    /// Whether what came can be the memory of a chip.
    fn is_whole(bytes: &[u8]) -> bool {
        // Of nothing but zeros the checksum is right as well, and a line that somebody holds down says that.
        one_wire(bytes) == 0 && bytes.iter().any(|&byte| byte != 0)
    }
}

impl Machine for Dallas {
    /// It asks all sensors of the bus to measure, as Unitemp does, because together they are not slower than one.
    fn measure(&mut self, is_started: bool) -> Next {
        let has_settings = matches!(self.address.model(), Model::Ds18b20 | Model::Ds1822);
        if is_started || !has_settings {
            self.last = DallasStep::Asked;
            let write = Bytes::new([Self::SKIP_ADDRESS, Self::MEASURE]);
            Next::Do(Step::OneWire { write, read: 0, is_power: true })
        } else {
            self.last = DallasStep::ReadSettings;
            self.memory()
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            DallasStep::ReadSettings if !Self::is_whole(bytes) => Next::Trouble(Trouble::Damaged),
            DallasStep::ReadSettings if bytes[4] == Self::FINEST => self.measure(true),
            DallasStep::ReadSettings => {
                self.last = DallasStep::WroteSettings;
                // The two before the bits are the alarm. Unitemp writes numbers of its own there, and all three to the
                // memory that stays without power, each time that it starts. That memory wears out, and a thermostat
                // would lose its limits. Without power the chip forgets what is written here, and is told again.
                let [a, b, c, d, e, f, g, h] = self.address.0;
                let (high, low) = (bytes[2], bytes[3]);
                let write = Bytes::new([
                    Self::MATCH_ADDRESS,
                    a,
                    b,
                    c,
                    d,
                    e,
                    f,
                    g,
                    h,
                    Self::WRITE_MEMORY,
                    high,
                    low,
                    Self::FINEST,
                ]);
                Next::Do(Step::OneWire { write, read: 0, is_power: false })
            }
            DallasStep::WroteSettings => self.measure(true),
            DallasStep::Asked => {
                self.last = DallasStep::Measured;
                wait(Self::TAKES_MS)
            }
            DallasStep::Measured => self.read(),
            DallasStep::Read if !Self::is_whole(bytes) => Next::Trouble(Trouble::Damaged),
            DallasStep::Read => {
                let number = f32::from(i16::from_le_bytes([bytes[0], bytes[1]]));
                let step = match self.address.model() {
                    Model::Ds18s20 => 2.0,
                    Model::Ds18b20 | Model::Ds1822 | Model::Other => 16.0,
                };
                Next::Reading(Reading::temperature(number / step))
            }
        }
    }
}
