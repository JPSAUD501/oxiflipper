// SPDX-License-Identifier: GPL-3.0-only

/// The chips whose ROM is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chip {
    Esp8266,
    Esp32,
    Esp32S2,
    Esp32C3,
    Esp32S3,
    Esp32C2,
    Esp32C5,
    Esp32H2,
    Esp32C6,
    Esp32P4,
}

/// An address in the ROM where each older chip has something else.
pub(crate) const MAGIC: u32 = 0x4000_1000;
/// The ESP32-P4 has nothing there. It is known by the date in a register of its SPI.
pub(crate) const DATE: u32 = 0x500D_0000;
const P4_DATE: u32 = 0x0220_7202;

/// The registers that send a command to the flash by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Registers {
    pub command: u32,
    pub user: u32,
    pub user_2: u32,
    /// How many bits are read, and how to write that 24 are.
    pub length: (u32, u32),
    pub data: u32,
}

/// Where the fuses say which pins the flash is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pins {
    /// They cannot be chosen.
    Fixed,
    /// Five numbers of five bits, as the ESP32 has them in the words 5 and 3.
    Split,
    /// Five numbers of six bits in the words 18 and 19, ready to be sent back.
    Whole,
}

struct Facts {
    name: &'static str,
    magic: &'static [u32],
    /// What the chip calls itself, when it knows the question.
    id: Option<u32>,
    spi: u32,
    fuses: u32,
    /// Where the address of the chip starts among the fuses.
    address: u32,
    pins: Pins,
    bootloader: u32,
}

/// The addresses, the values and the ids are from Espressif's esp-serial-flasher. Where the bootloader goes is from its
/// esptool, and the same for the chips that Momentum's app knows.
const fn facts(chip: Chip) -> Facts {
    const LATER: Facts = Facts {
        name: "",
        magic: &[],
        id: None,
        spi: 0x6000_3000,
        fuses: 0x600B_0800,
        address: 0x44,
        pins: Pins::Fixed,
        bootloader: 0,
    };
    match chip {
        Chip::Esp8266 => Facts { name: "ESP8266", magic: &[0xFFF0_C101], spi: 0x6000_0200, fuses: 0, ..LATER },
        Chip::Esp32 => Facts {
            name: "ESP32",
            magic: &[0x00F0_1D83],
            id: Some(0),
            spi: 0x3FF4_2000,
            fuses: 0x3FF5_A000,
            address: 0x04,
            pins: Pins::Split,
            bootloader: 0x1000,
        },
        Chip::Esp32S2 => Facts {
            name: "ESP32-S2",
            magic: &[0x0000_07C6],
            id: Some(2),
            spi: 0x3F40_2000,
            fuses: 0x3F41_A000,
            pins: Pins::Whole,
            bootloader: 0x1000,
            ..LATER
        },
        Chip::Esp32C3 => Facts {
            name: "ESP32-C3",
            magic: &[0x6921_506F, 0x1B31_506F, 0x4881_606F, 0x4361_606F],
            id: Some(5),
            spi: 0x6000_2000,
            fuses: 0x6000_8800,
            pins: Pins::Whole,
            ..LATER
        },
        Chip::Esp32S3 => Facts {
            name: "ESP32-S3",
            magic: &[0x0000_0009],
            id: Some(9),
            spi: 0x6000_2000,
            fuses: 0x6000_7000,
            pins: Pins::Whole,
            ..LATER
        },
        Chip::Esp32C2 => Facts {
            name: "ESP32-C2",
            magic: &[0x6F51_306F, 0x7C41_A06F],
            id: Some(12),
            spi: 0x6000_2000,
            fuses: 0x6000_8800,
            address: 0x40,
            ..LATER
        },
        Chip::Esp32C5 => Facts {
            name: "ESP32-C5",
            magic: &[0x1101_406F],
            id: Some(23),
            fuses: 0x600B_4800,
            bootloader: 0x2000,
            ..LATER
        },
        Chip::Esp32H2 => Facts { name: "ESP32-H2", magic: &[0xD7B7_3E80], id: Some(16), ..LATER },
        Chip::Esp32C6 => Facts { name: "ESP32-C6", magic: &[0x2CE0_806F], id: Some(13), ..LATER },
        Chip::Esp32P4 => Facts {
            name: "ESP32-P4",
            id: Some(18),
            spi: 0x5008_D000,
            fuses: 0x5012_D000,
            pins: Pins::Whole,
            bootloader: 0x2000,
            ..LATER
        },
    }
}

impl Chip {
    pub const ALL: [Self; 10] = [
        Self::Esp8266,
        Self::Esp32,
        Self::Esp32S2,
        Self::Esp32C3,
        Self::Esp32S3,
        Self::Esp32C2,
        Self::Esp32C5,
        Self::Esp32H2,
        Self::Esp32C6,
        Self::Esp32P4,
    ];

    pub const fn name(self) -> &'static str {
        facts(self).name
    }

    /// Where in the flash its ROM looks for the bootloader.
    pub const fn bootloader(self) -> u32 {
        facts(self).bootloader
    }

    /// Whether the ROM can go faster, check what it wrote, and tell the address of the chip. The one of the ESP8266 cannot.
    pub const fn is_able(self) -> bool {
        !matches!(self, Self::Esp8266)
    }

    pub(crate) fn of_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|chip| facts(*chip).id == Some(id))
    }

    pub(crate) fn of_magic(magic: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|chip| facts(*chip).magic.contains(&magic))
    }

    pub(crate) const fn of_date(date: u32) -> Option<Self> {
        if date & 0x07FF_FFFF == P4_DATE { Some(Self::Esp32P4) } else { None }
    }

    pub(crate) const fn registers(self) -> Registers {
        let base = facts(self).spi;
        const BITS: u32 = 24 - 1;
        let (user, user_2, length, data) = match self {
            Self::Esp8266 => (0x1C, 0x24, (0x20, BITS << 8), 0x40),
            Self::Esp32 => (0x1C, 0x24, (0x2C, BITS), 0x80),
            _ => (0x18, 0x20, (0x28, BITS), 0x58),
        };
        Registers {
            command: base,
            user: base + user,
            user_2: base + user_2,
            length: (base + length.0, length.1),
            data: base + data,
        }
    }

    /// The two words with the fuses for the pins of the flash.
    pub(crate) const fn fuses(self) -> Option<[u32; 2]> {
        let Facts { fuses, pins, .. } = facts(self);
        match pins {
            Pins::Fixed => None,
            Pins::Split => Some([fuses + 5 * 4, fuses + 3 * 4]),
            Pins::Whole => Some([fuses + 18 * 4, fuses + 19 * 4]),
        }
    }

    /// What those two words say, as the ROM wants to hear it. 0 is the pins that it would take by itself.
    pub(crate) fn pins(self, [first, second]: [u32; 2]) -> u32 {
        match facts(self).pins {
            Pins::Fixed => 0,
            Pins::Split => {
                let pins = first & 0xF_FFFF;
                // 30 and 31 are the pins 32 and 33.
                let pin = |word: u32, at: u32| {
                    let pin = (word >> at) & 0x1F;
                    if pin >= 30 { pin + 2 } else { pin }
                };
                let (clock, q, d, select) = (pin(pins, 0), pin(pins, 5), pin(pins, 10), pin(pins, 15));
                let hold = pin(second, 4);
                let is_doubled = clock == select || clock == d || clock == q || q == select || q == d;
                // Both all zeros and all ones are such.
                if is_doubled { 0 } else { hold << 24 | select << 18 | d << 12 | q << 6 | clock }
            }
            Pins::Whole => {
                const ALL: u32 = (1 << 30) - 1;
                let pins = (first >> 16 | (second & 0xF_FFFF) << 16) & ALL;
                if pins == ALL { 0 } else { pins }
            }
        }
    }

    /// The two words with the address of the chip.
    pub(crate) const fn address(self) -> [u32; 2] {
        let Facts { fuses, address, .. } = facts(self);
        [fuses + address, fuses + address + 4]
    }

    /// Whether the command that starts a write has a word more, for writing encrypted.
    pub(crate) const fn has_encryption(self) -> bool {
        !matches!(self, Self::Esp8266 | Self::Esp32)
    }

    /// How much to ask the ROM to erase. The one of the ESP8266 erases more than it is asked: as many sectors again, up to
    /// the end of the block of 16 where it starts.
    pub(crate) const fn erased(self, address: u32, length: u32) -> u32 {
        if !matches!(self, Self::Esp8266) {
            return length;
        }
        let sectors = length.div_ceil(SECTOR);
        let head = 16 - (address / SECTOR) % 16;
        let asked = if sectors <= head { sectors.div_ceil(2) } else { sectors - head };
        asked * SECTOR
    }
}

/// The least that a flash can erase.
pub(crate) const SECTOR: u32 = 4096;
