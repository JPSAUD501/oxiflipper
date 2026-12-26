// SPDX-License-Identifier: GPL-3.0-only

use crate::Needs;
use oxiflipper_stays::Stays;

/// How a remote says which one it is.
///
/// The order is the one in which they hear a signal. Some codes can be read as more than one protocol, and then the
/// first of them counts, so a new protocol goes where upstream has it (`lib/subghz/protocols/protocol_items.c`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
#[repr(u8)]
pub enum Protocol {
    GateTx,
    KeeLoq,
    StarLine,
    NiceFlo,
    Came,
    FaacSlh,
    NiceFlorS,
    CameTwee,
    CameAtomo,
    NeroSketch,
    Ido,
    Kia,
    HormannHsm,
    NeroRadio,
    SomfyTelis,
    SomfyKeytis,
    ScherKhan,
    Princeton,
    Linear,
    SecurityPlus2,
    SecurityPlus1,
    MegaCode,
    Holtek,
    ChamCode,
    PowerSmart,
    Marantec,
    Bett,
    Doitrand,
    PhoenixV2,
    /// Before [`Honeywell`](Self::Honeywell), which would take its codes.
    HoneywellSec,
    Honeywell,
    Magellan,
    IntertechnoV3,
    Clemsa,
    Ansonic,
    Smc5326,
    HoltekHt12x,
    LinearDelta3,
    Dooya,
    AlutechAt4n,
    KingGatesStylo4k,
    Mastercode,
    X10,
    HormannBiSecur,
    Legrand,
    DickertMahs,
    GangQi,
    Marantec24,
    Hollarm,
    Hay21,
    ReversRb2,
    Feron,
    Roger,
    Elplast,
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
    pub const COUNT: usize = Self::Elplast as usize + 1;

    pub fn all() -> impl Iterator<Item = Self> {
        crate::protocols::ALL.into_iter()
    }

    /// The name it has in files and on the screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::GateTx => "GateTX",
            Self::KeeLoq => "KeeLoq",
            Self::StarLine => "Star Line",
            Self::NiceFlo => "Nice FLO",
            Self::Came => "CAME",
            Self::FaacSlh => "Faac SLH",
            Self::NiceFlorS => "Nice FloR-S",
            Self::CameTwee => "CAME TWEE",
            Self::CameAtomo => "CAME Atomo",
            Self::NeroSketch => "Nero Sketch",
            Self::Ido => "iDo 117/111",
            Self::Kia => "KIA Seed",
            Self::HormannHsm => "Hormann HSM",
            Self::NeroRadio => "Nero Radio",
            Self::SomfyTelis => "Somfy Telis",
            Self::SomfyKeytis => "Somfy Keytis",
            Self::ScherKhan => "Scher-Khan",
            Self::Princeton => "Princeton",
            Self::Linear => "Linear",
            Self::SecurityPlus2 => "Security+ 2.0",
            Self::SecurityPlus1 => "Security+ 1.0",
            Self::MegaCode => "MegaCode",
            Self::Holtek => "Holtek",
            Self::ChamCode => "Cham_Code",
            Self::PowerSmart => "Power Smart",
            Self::Marantec => "Marantec",
            Self::Bett => "BETT",
            Self::Doitrand => "Doitrand",
            Self::PhoenixV2 => "Phoenix_V2",
            Self::HoneywellSec => "Honeywell Sec",
            Self::Honeywell => "Honeywell",
            Self::Magellan => "Magellan",
            Self::IntertechnoV3 => "Intertechno_V3",
            Self::Clemsa => "Clemsa",
            Self::Ansonic => "Ansonic",
            Self::Smc5326 => "SMC5326",
            Self::HoltekHt12x => "Holtek_HT12X",
            Self::LinearDelta3 => "LinearDelta3",
            Self::Dooya => "Dooya",
            Self::AlutechAt4n => "Alutech AT-4N",
            Self::KingGatesStylo4k => "KingGates Stylo4k",
            Self::Mastercode => "Mastercode",
            Self::X10 => "X10",
            Self::HormannBiSecur => "Hormann BiSecur",
            Self::Legrand => "Legrand",
            Self::DickertMahs => "Dickert_MAHS",
            Self::GangQi => "GangQi",
            Self::Marantec24 => "Marantec24",
            Self::Hollarm => "Hollarm",
            Self::Hay21 => "Hay21",
            Self::ReversRb2 => "Revers_RB2",
            Self::Feron => "Feron",
            Self::Roger => "Roger",
            Self::Elplast => "Elplast",
        }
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
