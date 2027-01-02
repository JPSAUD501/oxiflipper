// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// Everything that a card can turn out to be, in Momentum's order.
///
/// A protocol stands on its [parent](Self::parent): a MIFARE DESFire is an ISO14443-4A card, which is an ISO14443-3A one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Stays)]
pub enum Protocol {
    Iso14443_3a,
    Iso14443_3b,
    Iso14443_4a,
    Iso14443_4b,
    Iso15693_3,
    Felica,
    Ultralight,
    Classic,
    Plus,
    Desfire,
    Slix,
    St25tb,
    Ntag4xx,
    Type4,
    Emv,
}

use Protocol::*;

/// What versions 2 and 3 of a file call the kinds that they can hold. The rest have the name of the model.
const OLD_NAMES: [(&str, Protocol); 6] = [
    ("UID", Iso14443_3a),
    ("ISO15693", Iso15693_3),
    ("Mifare Classic", Classic),
    ("Mifare Plus", Plus),
    ("Mifare DESFire", Desfire),
    ("EMV", Emv),
];

/// In versions 2 and 3, an Ultralight or an NTAG has the name of its model in the place of its kind.
const OLD_ULTRALIGHTS: [&str; 12] = [
    "Mifare Ultralight",
    "Mifare Ultralight C",
    "NTAG203",
    "Mifare Ultralight 11",
    "Mifare Ultralight 21",
    "NTAG213",
    "NTAG215",
    "NTAG216",
    "NTAG I2C 1K",
    "NTAG I2C 2K",
    "NTAG I2C Plus 1K",
    "NTAG I2C Plus 2K",
];

impl Protocol {
    pub const ALL: [Self; 15] = [
        Iso14443_3a,
        Iso14443_3b,
        Iso14443_4a,
        Iso14443_4b,
        Iso15693_3,
        Felica,
        Ultralight,
        Classic,
        Plus,
        Desfire,
        Slix,
        St25tb,
        Ntag4xx,
        Type4,
        Emv,
    ];

    /// Its name in a file.
    pub const fn name(self) -> &'static str {
        match self {
            Iso14443_3a => "ISO14443-3A",
            Iso14443_3b => "ISO14443-3B",
            Iso14443_4a => "ISO14443-4A",
            Iso14443_4b => "ISO14443-4B",
            Iso15693_3 => "ISO15693-3",
            Felica => "FeliCa",
            Ultralight => "NTAG/Ultralight",
            Classic => "Mifare Classic",
            Plus => "Mifare Plus",
            Desfire => "Mifare DESFire",
            Slix => "SLIX",
            St25tb => "ST25TB",
            Ntag4xx => "NTAG4xx",
            Type4 => "Type 4 Tag",
            Emv => "EMV",
        }
    }

    pub const fn parent(self) -> Option<Self> {
        match self {
            Iso14443_3a | Iso14443_3b | Iso15693_3 | Felica | St25tb => None,
            Iso14443_4a | Ultralight | Classic => Some(Iso14443_3a),
            Iso14443_4b => Some(Iso14443_3b),
            Slix => Some(Iso15693_3),
            Plus | Desfire | Ntag4xx | Type4 | Emv => Some(Iso14443_4a),
        }
    }

    /// Whether it stands on the other one, directly or not.
    pub fn is_above(self, other: Self) -> bool {
        self.parent().is_some_and(|parent| parent == other || parent.is_above(other))
    }

    /// The kind that a file of version 4 names.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|protocol| protocol.name() == name)
    }

    /// The kind that a file of version 2 or 3 names, and the model when it names that instead.
    pub fn with_old_name(name: &str) -> Option<(Self, Option<&'static str>)> {
        let kind = OLD_NAMES.iter().find(|(old, _)| *old == name).map(|(_, protocol)| (*protocol, None));
        kind.or_else(|| OLD_ULTRALIGHTS.iter().find(|old| **old == name).map(|model| (Ultralight, Some(*model))))
    }
}
