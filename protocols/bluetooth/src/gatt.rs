// SPDX-License-Identifier: GPL-3.0-only

/// The number of a service or of a characteristic. The short ones are Bluetooth's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Uuid {
    Short(u16),
    Long(u128),
}

/// What the other side can do with a characteristic, in the byte that Bluetooth has for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Properties(u8);

/// What the link needs before the other side can read or write the value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Security {
    /// Nobody hears it, but whoever is there may have paired without a code.
    Encrypted,
    /// Paired with a code, so that the person knows who is there.
    Authenticated,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Always(u16),
    UpTo(u16),
}

/// Says which report of a keyboard a characteristic is: its number, and which way it goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportReference {
    /// To the computer.
    Input(u8),
    /// From the computer.
    Output(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Characteristic {
    pub uuid: Uuid,
    pub properties: Properties,
    pub security: Security,
    pub size: Size,
    /// Goes in a descriptor of its own.
    pub report: Option<ReportReference>,
}

/// A service and its characteristics, in their order. `P` names each of them, so that whoever has the radio can say in a
/// `match` what is in it.
#[derive(Debug)]
pub struct Service<P: 'static> {
    pub uuid: Uuid,
    pub parts: &'static [(P, Characteristic)],
    /// Places that upstream keeps and does not use. The services after it start later because of them.
    pub(crate) spare: u8,
}

impl Uuid {
    /// The number of the descriptor that holds a [`ReportReference`].
    pub const REPORT_REFERENCE: Self = Self::Short(0x2908);
    /// The long form of Bluetooth's own numbers, from the Core Specification, Vol 3, Part B, 2.5.1. The short one goes in
    /// above it.
    const BASE: u128 = 0x0000_0000_0000_1000_8000_0080_5F9B_34FB;

    /// The same number in one form only. To the other side both are the same service.
    pub const fn shortest(self) -> Self {
        match self {
            Self::Long(long) if (long ^ Self::BASE) & !(0xFFFF << 96) == 0 => Self::Short((long >> 96) as u16),
            uuid => uuid,
        }
    }
}

impl Properties {
    pub const READ: Self = Self(0x02);
    pub const WRITE_WITHOUT_RESPONSE: Self = Self(0x04);
    pub const WRITE: Self = Self(0x08);
    pub const NOTIFY: Self = Self(0x10);
    pub const INDICATE: Self = Self(0x20);

    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    /// None when there is one among them that is not here.
    pub const fn from_bits(bits: u8) -> Option<Self> {
        let known = Self::READ.0 | Self::WRITE_WITHOUT_RESPONSE.0 | Self::WRITE.0 | Self::NOTIFY.0 | Self::INDICATE.0;
        if bits & !known == 0 { Some(Self(bits)) } else { None }
    }

    pub const fn can_be_written(self) -> bool {
        self.has(Self::WRITE) || self.has(Self::WRITE_WITHOUT_RESPONSE)
    }

    /// The other side can ask to be told, in a descriptor that the radio makes for it.
    pub const fn can_tell(self) -> bool {
        self.has(Self::NOTIFY) || self.has(Self::INDICATE)
    }
}

impl Size {
    pub const fn longest(self) -> u16 {
        match self {
            Self::Always(length) | Self::UpTo(length) => length,
        }
    }
}

impl ReportReference {
    pub const fn bytes(self) -> [u8; 2] {
        match self {
            Self::Input(number) => [number, 1],
            Self::Output(number) => [number, 2],
        }
    }
}

impl Characteristic {
    /// Itself and its value, what turns its messages on, and what says which report it is.
    pub const fn places(&self) -> u8 {
        2 + self.properties.can_tell() as u8 + self.report.is_some() as u8
    }
}

impl<P> Service<P> {
    /// Only [`battery`](crate::battery) has places to spare.
    pub const fn new(uuid: Uuid, parts: &'static [(P, Characteristic)]) -> Self {
        Self { uuid, parts, spare: 0 }
    }

    /// How many places it takes in the table of the radio.
    pub const fn places(&self) -> u8 {
        let mut places = 1 + self.spare;
        let mut part = 0;
        while part < self.parts.len() {
            places += self.parts[part].1.places();
            part += 1;
        }
        places
    }
}
