// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use oxiflipper_nfc::Bytes;
use oxiflipper_nfc::apdu::Status;
use oxiflipper_nfc::blocks::Message;

use crate::commands::{NATIVE_DONE, NATIVE_MORE, native};

/// What a chip of NXP says about itself.
///
/// It is as the card gave it. The last byte is only there for some batches, and zero when it is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Version(pub [u8; Self::LENGTH]);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Chip {
    Ntag413,
    Ntag424,
    /// It notices when its seal is broken.
    Ntag424Tamper,
    OtherNtag4xx,
    Desfire,
    Other,
}

/// One half of the chip: what it is made of, or the program in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Program {
    pub vendor: u8,
    pub kind: u8,
    pub subtype: u8,
    pub major: u8,
    pub minor: u8,
    /// The upper seven bits are the power of two. With the lowest bit, it has more than that, and less than twice as much.
    pub storage: u8,
    pub protocol: u8,
}

impl Version {
    pub const LENGTH: usize = 29;

    pub fn chip(&self) -> Chip {
        let hardware = self.hardware();
        match (hardware.kind & 0x0F, hardware.major) {
            (4, 0x10) => Chip::Ntag413,
            (4, 0x30) if hardware.subtype & 8 != 0 => Chip::Ntag424Tamper,
            (4, 0x30) => Chip::Ntag424,
            (4, _) => Chip::OtherNtag4xx,
            (1, _) => Chip::Desfire,
            _ => Chip::Other,
        }
    }

    pub const fn is_ntag4xx(&self) -> bool {
        self.0[1] & 0x0F == 4
    }

    pub fn hardware(&self) -> Program {
        self.program(0)
    }

    pub fn software(&self) -> Program {
        self.program(7)
    }

    fn program(&self, start: usize) -> Program {
        let at = |place: usize| self.0[start + place];
        Program {
            vendor: at(0),
            kind: at(1),
            subtype: at(2),
            major: at(3),
            minor: at(4),
            storage: at(5),
            protocol: at(6),
        }
    }

    /// The number of the chip. The one that it shows to every reader can be another one each time.
    pub fn uid(&self) -> &[u8] {
        &self.0[14..21]
    }

    /// 36 bits.
    pub fn batch(&self) -> u64 {
        self.0[21..26].iter().fold(0, |all, byte| all << 8 | u64::from(*byte)) >> 4
    }

    /// The key that the maker put on it, a number of 5 bits. Of the batches that have a byte for it, it is in that one.
    pub fn maker_key(&self) -> u8 {
        (self.0[25] & 0x0F) << 1 | self.0[26] >> 7
    }

    /// The byte that says more of that key. Not every batch has one.
    pub fn maker_key_id(&self) -> u8 {
        self.0[28]
    }

    /// In which week and year it was made. Both are read as if their hexadecimal digits were decimal ones.
    pub fn made(&self) -> (u8, u8) {
        (self.0[26] & 0x7F, self.0[27])
    }
}

/// How many bytes each file of an NTAG 4xx has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sizes {
    pub container: u16,
    /// With the two bytes that say how long the message is.
    pub message: u16,
    /// Of the maker's own, which needs a key. 0 is none.
    pub own: u16,
}

impl Chip {
    /// As the datasheets of NXP and Momentum have them.
    pub const fn sizes(self) -> Option<Sizes> {
        match self {
            Self::Ntag413 => Some(Sizes { container: 32, message: 128, own: 0 }),
            Self::Ntag424 | Self::Ntag424Tamper => Some(Sizes { container: 32, message: 256, own: 128 }),
            Self::OtherNtag4xx | Self::Desfire | Self::Other => None,
        }
    }
}

/// Asks for the version, which comes in three parts.
#[derive(Default, Debug)]
pub struct VersionReader(Bytes<{ Version::LENGTH }>);

impl VersionReader {
    pub fn ask(&self, message: &mut Message) {
        native(if self.0.is_empty() { 0x60 } else { 0xAF }, &[], message);
    }

    /// Whether there is more to ask for, and the version when it is over. A card of another maker has none.
    pub fn told(&mut self, data: &[u8], status: Status) -> Option<Option<Version>> {
        self.0.extend(data);
        if status == NATIVE_MORE && !data.is_empty() && !self.0.is_cut() {
            return None;
        }
        let is_whole = status == NATIVE_DONE && !self.0.is_cut() && self.0.len() >= Version::LENGTH - 1;
        let mut version = [0; Version::LENGTH];
        version.iter_mut().zip(self.0.iter()).for_each(|(place, byte)| *place = *byte);
        Some(is_whole.then_some(Version(version)))
    }
}
