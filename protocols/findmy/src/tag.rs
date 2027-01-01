// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, AddressKind, Beacon, LONGEST, Pace, Power, structures};
use oxiflipper_stays::Stays;

use crate::{PublicKey, Seconds, Strength};

/// Who looks for the tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Network {
    Apple,
    Samsung,
    Tile,
}

/// What a device sends to be found: an address, and data of the size that its network has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Tag {
    network: Network,
    address: Address,
    data: [u8; LONGEST],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TagFault {
    /// The data of this network has another size.
    Length { expected: usize, found: usize },
    /// The parts of the data say that they are longer than it is, so a digit is wrong or missing.
    Parts,
}

/// What an Apple tag says of its battery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Battery {
    Full,
    Medium,
    Low,
    Critical,
}

/// The part of an Apple tag that comes before its key: 30 bytes of the maker Apple, of the kind of a tag that is away from
/// its owner, and of these 25.
const APPLE: [u8; 6] = [0x1E, 0xFF, 0x4C, 0x00, 0x12, 0x19];
const APPLE_BATTERY: usize = 6;
const APPLE_KEY: core::ops::Range<usize> = 7..29;
const APPLE_KEY_TOP: usize = 29;

/// Upstream has this one until there is a tag.
const PLACEHOLDER: Address = Address([0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);

impl Network {
    pub const ALL: [Self; 3] = [Self::Apple, Self::Samsung, Self::Tile];

    /// How many bytes its tags send.
    pub const fn length(self) -> usize {
        match self {
            Self::Apple | Self::Samsung => 31,
            Self::Tile => 21,
        }
    }

    /// The network whose number is in the data. The numbers are the ones that Bluetooth gave to Samsung and to Tile, and
    /// the bytes of a tag of Apple. None when it is of none or of a kind that is not known.
    pub fn of(data: &[u8]) -> Option<Self> {
        const COMPLETE_SERVICES: u8 = 0x03;
        const SOME_SERVICES: u8 = 0x02;
        const SERVICE_DATA: u8 = 0x16;
        const MAKER_DATA: u8 = 0xFF;
        structures(data).map_while(Result::ok).find_map(|(kind, bytes)| match (kind, bytes) {
            (MAKER_DATA, [0x4C, 0x00, 0x12, 0x19, ..]) => Some(Self::Apple),
            (COMPLETE_SERVICES | SOME_SERVICES | SERVICE_DATA, [low, high, ..]) => {
                match u16::from_le_bytes([*low, *high]) {
                    0xFD59 | 0xFD5A | 0xFD69 => Some(Self::Samsung),
                    0xFD84 | 0xFEEC | 0xFEED => Some(Self::Tile),
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// As upstream's file has it.
    pub const fn number(self) -> u32 {
        self as u32
    }

    pub fn of_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|network| network.number() == number)
    }
}

impl Battery {
    pub const fn of_percent(percent: u8) -> Self {
        match percent {
            81.. => Self::Full,
            51.. => Self::Medium,
            21.. => Self::Low,
            _ => Self::Critical,
        }
    }

    const fn byte(self) -> u8 {
        match self {
            Self::Full => 0x00,
            Self::Medium => 0x50,
            Self::Low => 0xA0,
            Self::Critical => 0xF0,
        }
    }
}

impl Tag {
    pub fn new(network: Network, address: Address, data: &[u8]) -> Result<Self, TagFault> {
        let tag = Self::kept(network, address, data)?;
        if structures(data).any(|part| part.is_err()) {
            return Err(TagFault::Parts);
        }
        Ok(tag)
    }

    /// Like [`Tag::new`], for one that is in use already. What its owner sends is up to them.
    pub fn kept(network: Network, address: Address, data: &[u8]) -> Result<Self, TagFault> {
        let mut bytes = [0; LONGEST];
        let (expected, found) = (network.length(), data.len());
        match bytes.get_mut(..expected) {
            Some(room) if room.len() == found => room.copy_from_slice(data),
            _ => return Err(TagFault::Length { expected, found }),
        }
        Ok(Self { network, address, data: bytes })
    }

    /// The tag that Apple's network finds with this key. Six bytes of the key are the address, and since the two top bits
    /// of an address are not free, they go in the data.
    pub fn of_key(key: &PublicKey) -> Self {
        let [a, b, c, d, e, f, rest @ ..] = key.0;
        let mut data = [0; LONGEST];
        data[..APPLE.len()].copy_from_slice(&APPLE);
        data[APPLE_KEY].copy_from_slice(&rest);
        data[APPLE_KEY_TOP] = a >> 6;
        Self { network: Network::Apple, address: Address([a | 0xC0, b, c, d, e, f]), data }
    }

    pub const fn network(&self) -> Network {
        self.network
    }

    pub const fn address(&self) -> Address {
        self.address
    }

    /// The data as it was put in.
    pub fn data(&self) -> &[u8] {
        self.data.get(..self.network.length()).unwrap_or(&[])
    }

    /// The data to send. Only a tag of Apple says how its battery is.
    pub fn data_with(&self, battery: Battery) -> [u8; LONGEST] {
        let mut data = self.data;
        if self.network == Network::Apple {
            data[APPLE_BATTERY] = battery.byte();
        }
        data
    }

    /// What to send. It has the level of the battery in it, so whoever sends it asks again when the level changes.
    pub fn beacon(&self, every: Seconds, strength: Strength, battery: Battery) -> Option<Beacon> {
        /// So that two tags with the same time do not go on sending over each other.
        const SPREAD_MS: u32 = 150;
        let every = u32::from(every.get()) * 1000;
        let power = Power::up_to_dbm(strength.get().cast_signed());
        let data = self.data_with(battery);
        let data = data.get(..self.network.length())?;
        Beacon::new(self.address, self.kind(), Pace::between(every, every + SPREAD_MS), power, data)
    }

    const fn kind(&self) -> AddressKind {
        match (self.network, self.address.0) {
            (Network::Apple, [0xC0..=0xFF, ..]) => AddressKind::RandomStatic,
            _ => AddressKind::Public,
        }
    }

    /// What upstream writes when there is no tag.
    pub(crate) const fn placeholder() -> Self {
        let mut data = [0; LONGEST];
        let mut at = 0;
        while at < APPLE.len() {
            data[at] = APPLE[at];
            at += 1;
        }
        Self { network: Network::Apple, address: PLACEHOLDER, data }
    }

    /// Whether no network can find it, because it still has the address or the key of nobody.
    pub(crate) fn is_placeholder(&self) -> bool {
        let is_empty = |range| self.data.get::<core::ops::Range<usize>>(range).is_some_and(|key| *key == [0; 22]);
        self.address == PLACEHOLDER || self.network == Network::Apple && is_empty(APPLE_KEY)
    }
}
