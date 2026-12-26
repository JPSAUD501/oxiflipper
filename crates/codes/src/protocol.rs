// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::Needs;

/// Each protocol, with its name in files and on the screen, and how many bits its codes can have.
macro_rules! protocols {
    ($($(#[$more:meta])* $Name:ident = $name:literal, $bits:pat,)+) => {
        /// How a remote says which one it is.
        ///
        /// The order is the one in which they hear a signal. Some codes can be read as more than one protocol, and then
        /// the first of them counts, so a new protocol goes where upstream has it
        /// (`lib/subghz/protocols/protocol_items.c`).
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        #[repr(u8)]
        pub enum Protocol {
            $($(#[$more])* $Name,)+
        }

        impl Protocol {
            pub const ALL: &'static [Self] = &[$(Self::$Name),+];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$Name => $name,)+
                }
            }

            pub const fn fits(self, bits: u16) -> bool {
                match self {
                    $(Self::$Name => matches!(bits, $bits),)+
                }
            }
        }
    };
}

protocols! {
    GateTx = "GateTX", 24,
    KeeLoq = "KeeLoq", 64,
    StarLine = "Star Line", 64,
    NiceFlo = "Nice FLO", 12..=24,
    Came = "CAME", 1..=42,
    FaacSlh = "Faac SLH", 64,
    NiceFlorS = "Nice FloR-S", 52 | 72,
    CameTwee = "CAME TWEE", 54,
    CameAtomo = "CAME Atomo", 62,
    NeroSketch = "Nero Sketch", 40,
    Ido = "iDo 117/111", 48,
    Kia = "KIA Seed", 61,
    HormannHsm = "Hormann HSM", 44,
    NeroRadio = "Nero Radio", 56 | 57,
    SomfyTelis = "Somfy Telis", 56,
    SomfyKeytis = "Somfy Keytis", 80,
    ScherKhan = "Scher-Khan", _,
    Princeton = "Princeton", 24,
    Linear = "Linear", 10,
    SecurityPlus2 = "Security+ 2.0", 62,
    SecurityPlus1 = "Security+ 1.0", 42,
    MegaCode = "MegaCode", 24,
    Holtek = "Holtek", 40,
    ChamCode = "Cham_Code", 7..=9,
    PowerSmart = "Power Smart", 64,
    Marantec = "Marantec", 49,
    Bett = "BETT", 18,
    Doitrand = "Doitrand", 37,
    PhoenixV2 = "Phoenix_V2", 52,
    /// Before [`Honeywell`](Self::Honeywell), which would take its codes.
    HoneywellSec = "Honeywell Sec", 62..=64,
    Honeywell = "Honeywell", 48,
    Magellan = "Magellan", 32,
    IntertechnoV3 = "Intertechno_V3", 32 | 36,
    Clemsa = "Clemsa", 18,
    Ansonic = "Ansonic", 12,
    Smc5326 = "SMC5326", 25,
    HoltekHt12x = "Holtek_HT12X", 12,
    LinearDelta3 = "LinearDelta3", 8,
    Dooya = "Dooya", 40,
    AlutechAt4n = "Alutech AT-4N", 72,
    KingGatesStylo4k = "KingGates Stylo4k", 89,
    Mastercode = "Mastercode", 36,
    X10 = "X10", 32,
    HormannBiSecur = "Hormann BiSecur", 176,
    Legrand = "Legrand", 18,
    DickertMahs = "Dickert_MAHS", 36..=64,
    GangQi = "GangQi", 34,
    Marantec24 = "Marantec24", 24,
    Hollarm = "Hollarm", 42,
    Hay21 = "Hay21", 21,
    ReversRb2 = "Revers_RB2", 64,
    Feron = "Feron", 32,
    Roger = "Roger", 28,
    Elplast = "Elplast", 18,
}

/// Protocols that a person can hide together, when their neighbors send them all day.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Group {
    Cars,
    Alarms,
    Sensors,
    Princeton,
    NiceFlorS,
}

/// The protocols to listen for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Selection(u64);

impl Protocol {
    pub const COUNT: usize = Self::ALL.len();

    pub fn all() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied()
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|protocol| protocol.name() == name)
    }

    /// Whether each press sends another code, so that a copy of one is worth nothing without what makes the next.
    pub const fn is_rolling(self) -> bool {
        matches!(
            self,
            Self::KeeLoq
                | Self::StarLine
                | Self::FaacSlh
                | Self::NiceFlorS
                | Self::CameAtomo
                | Self::Ido
                | Self::Kia
                | Self::SomfyTelis
                | Self::SomfyKeytis
                | Self::ScherKhan
                | Self::SecurityPlus2
                | Self::SecurityPlus1
                | Self::PhoenixV2
                | Self::AlutechAt4n
                | Self::KingGatesStylo4k
                | Self::X10
                | Self::HormannBiSecur
                | Self::Hay21
        )
    }

    pub const fn group(self) -> Option<Group> {
        match self {
            Self::StarLine | Self::Kia | Self::ScherKhan => Some(Group::Cars),
            Self::GangQi | Self::Hollarm => Some(Group::Alarms),
            Self::HoneywellSec | Self::Honeywell | Self::Magellan | Self::Legrand | Self::Feron => Some(Group::Sensors),
            Self::Princeton => Some(Group::Princeton),
            Self::NiceFlorS => Some(Group::NiceFlorS),
            _ => None,
        }
    }

    /// Upstream only shows the two that it does not save.
    pub const fn can_be_saved(self) -> bool {
        !matches!(self, Self::Kia | Self::X10)
    }

    pub const fn can_be_sent(self) -> bool {
        self.can_be_saved() && !matches!(self, Self::Ido | Self::ScherKhan)
    }

    pub const fn needs(self) -> Needs {
        match self {
            Self::KeeLoq | Self::StarLine | Self::FaacSlh | Self::KingGatesStylo4k => Needs::Maker,
            Self::NiceFlorS => Needs::NiceFlorSTable,
            Self::AlutechAt4n => Needs::AlutechAt4nTable,
            _ => Needs::Nothing,
        }
    }

    const fn bit(self) -> u64 {
        1 << self as u8
    }
}

impl Selection {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(u64::MAX >> (64 - Protocol::COUNT));

    pub const fn with(self, protocol: Protocol) -> Self {
        Self(self.0 | protocol.bit())
    }

    pub fn without(self, group: Group) -> Self {
        let hidden = Protocol::all().filter(|protocol| protocol.group() == Some(group));
        Self(hidden.fold(self.0, |rest, protocol| rest & !protocol.bit()))
    }

    pub const fn has(self, protocol: Protocol) -> bool {
        self.0 & protocol.bit() != 0
    }
}
