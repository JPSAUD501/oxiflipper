// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Carrier;
use oxiflipper_stays::Stays;

/// A protocol, in the order in which it is asked: when several hear a card in the same signal, the first one has it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub enum Protocol {
    Em4100,
    Em4100Rf32,
    Em4100Rf16,
    Electra,
    H10301,
    Idteck,
    Indala26,
    IoProx,
    Awid,
    FdxA,
    FdxB,
    HidProx,
    HidExtended,
    Pyramid,
    Viking,
    Jablotron,
    Paradox,
    PacStanley,
    Keri,
    Gallagher,
    Nexwatch,
    RadioKey,
    GProx2,
    Noralsy,
    InstaFob,
}

/// What a card changes in the field, which decides how the reader has to listen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Demodulation {
    /// The strength. Cards that change their frequency are heard this way too.
    Ask,
    /// The phase.
    Psk,
}

impl Demodulation {
    /// The field that a reader makes to listen this way.
    pub const fn field(self) -> Carrier {
        match self {
            Self::Ask => Carrier { frequency: 125_000, duty: 500_000 },
            Self::Psk => Carrier { frequency: 62_500, duty: 250_000 },
        }
    }
}

struct Facts {
    name: &'static str,
    manufacturer: Option<&'static str>,
    size: usize,
    rereads: u8,
}

impl Protocol {
    pub const ALL: [Self; 25] = [
        Self::Em4100,
        Self::Em4100Rf32,
        Self::Em4100Rf16,
        Self::Electra,
        Self::H10301,
        Self::Idteck,
        Self::Indala26,
        Self::IoProx,
        Self::Awid,
        Self::FdxA,
        Self::FdxB,
        Self::HidProx,
        Self::HidExtended,
        Self::Pyramid,
        Self::Viking,
        Self::Jablotron,
        Self::Paradox,
        Self::PacStanley,
        Self::Keri,
        Self::Gallagher,
        Self::Nexwatch,
        Self::RadioKey,
        Self::GProx2,
        Self::Noralsy,
        Self::InstaFob,
    ];

    const fn facts(self) -> Facts {
        let (name, manufacturer, size, rereads) = match self {
            Self::Em4100 => ("EM4100", Some("EM-Micro"), 5, 3),
            Self::Em4100Rf32 => ("EM4100/32", Some("EM-Micro"), 5, 3),
            Self::Em4100Rf16 => ("EM4100/16", Some("EM-Micro"), 5, 3),
            Self::Electra => ("Electra", Some("Electra"), 8, 3),
            Self::H10301 => ("H10301", Some("HID"), 3, 3),
            Self::Idteck => ("Idteck", Some("IDTECK"), 8, 6),
            Self::Indala26 => ("Indala26", Some("Motorola"), 4, 6),
            Self::IoProx => ("IoProxXSF", Some("Kantech"), 4, 3),
            Self::Awid => ("AWID", Some("AWID"), 9, 3),
            Self::FdxA => ("FDX-A", Some("FECAVA"), 5, 3),
            Self::FdxB => ("FDX-B", Some("ISO"), 11, 3),
            Self::HidProx => ("HIDProx", None, 6, 6),
            Self::HidExtended => ("HIDExt", None, 12, 3),
            Self::Pyramid => ("Pyramid", Some("Farpointe"), 4, 3),
            Self::Viking => ("Viking", Some("Viking"), 4, 3),
            Self::Jablotron => ("Jablotron", Some("Jablotron"), 5, 3),
            Self::Paradox => ("Paradox", Some("Paradox"), 6, 3),
            Self::PacStanley => ("PAC/Stanley", None, 4, 3),
            Self::Keri => ("Keri", Some("Keri"), 4, 6),
            Self::Gallagher => ("Gallagher", Some("Gallagher"), 8, 3),
            Self::Nexwatch => ("Nexwatch", Some("Honeywell"), 8, 6),
            Self::RadioKey => ("Radio Key", Some("Securakey"), 6, 3),
            Self::GProx2 => ("GProxII", Some("Guardall"), 12, 3),
            Self::Noralsy => ("Noralsy", Some("Noralsy"), 12, 3),
            Self::InstaFob => ("InstaFob", Some("Hillman Group"), 8, 3),
        };
        Facts { name, manufacturer, size, rereads }
    }

    /// The name it has in files and on the screen.
    pub const fn name(self) -> &'static str {
        self.facts().name
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|protocol| protocol.name() == name)
    }

    /// Who makes the cards, where that is one company.
    pub const fn manufacturer(self) -> Option<&'static str> {
        self.facts().manufacturer
    }

    /// How many bytes a file keeps of a card.
    pub const fn size(self) -> usize {
        self.facts().size
    }

    /// How often the same card has to come again before it is believed. Noise can look like those that have little that
    /// adds up.
    pub const fn rereads(self) -> u8 {
        self.facts().rereads
    }

    /// The way to listen that finds it.
    pub const fn demodulation(self) -> Demodulation {
        match self {
            Self::Idteck | Self::Indala26 | Self::Keri | Self::Nexwatch => Demodulation::Psk,
            _ => Demodulation::Ask,
        }
    }

    /// Whether listening this way finds it too.
    pub fn is_heard_as(self, demodulation: Demodulation) -> bool {
        let is_strong = matches!(self, Self::Em4100 | Self::Em4100Rf32 | Self::Em4100Rf16 | Self::Electra);
        is_strong || self.demodulation() == demodulation
    }
}
