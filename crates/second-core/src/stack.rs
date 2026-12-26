// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// In the order in which they came out.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
}

/// What ST's core can do. There is one binary for each kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Full,
    /// Only the radio, for who brings all that is above it.
    Hci,
    /// The one that comes with the Flipper: a device that others connect to.
    Light,
    Beacon,
    Basic,
    FullExtended,
    HciExtended,
    /// Thread, Zigbee, or one that came later.
    Other(u8),
}

/// The Bluetooth that is on the second core.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stack {
    pub version: Version,
    pub kind: Kind,
    pub branch: u8,
    /// 1 is a release.
    pub release: u8,
    pub memory: Memory,
}

/// What the second core keeps for itself, in KB. The flash is in pages of 4 KB.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Memory {
    pub sram2b: u8,
    pub sram2a: u8,
    pub sram1: u8,
    pub flash_pages: u8,
}

/// What the second core says about itself when it is up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    /// None when there is no Bluetooth on it.
    pub stack: Option<Stack>,
    /// ST's program that installs one, and that is always there. ST calls it FUS.
    pub installer: Version,
    pub installer_memory: Memory,
}

/// Why a stack cannot do what the device needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unfit {
    TooOld,
    OtherKind,
}

impl Version {
    const fn read(word: u32) -> Self {
        let [_, patch, minor, major] = word.to_le_bytes();
        Self { major, minor, patch }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Kind {
    const fn read(number: u8) -> Self {
        match number {
            1 => Self::Full,
            2 => Self::Hci,
            3 => Self::Light,
            4 => Self::Beacon,
            5 => Self::Basic,
            6 => Self::FullExtended,
            7 => Self::HciExtended,
            other => Self::Other(other),
        }
    }

    /// ST's number for it.
    pub const fn number(self) -> u8 {
        match self {
            Self::Full => 1,
            Self::Hci => 2,
            Self::Light => 3,
            Self::Beacon => 4,
            Self::Basic => 5,
            Self::FullExtended => 6,
            Self::HciExtended => 7,
            Self::Other(number) => number,
        }
    }
}

/// The letters that upstream writes after the version, or the number of one that has none.
impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Full => "F",
            Self::Hci => "H",
            Self::Light => "L",
            Self::Beacon => "Be",
            Self::Basic => "Ba",
            Self::FullExtended => "F+",
            Self::HciExtended => "H+",
            Self::Other(number) => return write!(f, "{number:X}"),
        })
    }
}

impl Memory {
    const fn read(word: u32) -> Self {
        let [flash_pages, sram1, sram2a, sram2b] = word.to_le_bytes();
        Self { sram2b, sram2a, sram1, flash_pages }
    }
}

impl Stack {
    /// The oldest that upstream takes.
    pub const OLDEST: Version = Version { major: 1, minor: 12, patch: 0 };

    /// Whether the device can be found, paired with and talked to with it.
    pub fn check(&self) -> Result<(), Unfit> {
        if !matches!(self.kind, Kind::Light | Kind::Full) {
            Err(Unfit::OtherKind)
        } else if self.version < Self::OLDEST {
            Err(Unfit::TooOld)
        } else {
            Ok(())
        }
    }

    /// Whether it changes the clocks when it is asked, as who sleeps deeply needs. An older one does not know the command.
    pub fn changes_clocks(&self) -> bool {
        self.version >= Version { major: 1, minor: 20, patch: 0 }
    }
}

impl Found {
    /// How many words the second core may write. Bluetooth writes the first 8, and the installer writes all.
    pub const WORDS: usize = 13;

    /// From the place in the shared memory where the second core writes it. The installer writes the same in another
    /// order, and says so in the first word.
    pub const fn read(words: &[u32; Self::WORDS]) -> Self {
        const BY_THE_INSTALLER: u32 = 0xA946_56B9;
        let (installer, installer_memory, version, memory, kind) = match *words {
            [BY_THE_INSTALLER, _, _, installer, installer_memory, version, memory, kind, ..] => {
                (installer, installer_memory, version, memory, kind)
            }
            [_, installer, installer_memory, _, version, memory, kind, ..] => {
                (installer, installer_memory, version, memory, kind)
            }
        };
        let marks = version as u8;
        let stack = Stack {
            version: Version::read(version),
            kind: Kind::read(kind as u8),
            branch: marks >> 4,
            release: marks & 0xF,
            memory: Memory::read(memory),
        };
        Self {
            stack: if version == 0 { None } else { Some(stack) },
            installer: Version::read(installer),
            installer_memory: Memory::read(installer_memory),
        }
    }
}
