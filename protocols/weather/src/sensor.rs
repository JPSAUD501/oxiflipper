// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// The kinds of weather sensors, in the order in which upstream listens for them (`protocol_items.c`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
#[repr(u8)]
pub enum Sensor {
    /// Also sold as nor-tec 73383 and DAY 73365.
    Infactory,
    ThermoProTx4,
    NexusTh,
    GtWt02,
    GtWt03,
    Acurite606Tx,
    Acurite609Txc,
    Acurite986,
    /// TX-3 to TX-7U. Temperature and humidity come in messages of their own.
    LacrosseTx,
    Tx141ThBv2,
    /// Oregon Scientific, version 2.1.
    Oregon2,
    /// Oregon Scientific, version 3.0.
    Oregon3,
    Acurite592Txr,
    /// F007TH and F012TH, TFA 30.3208.02 and SwitchDoc F016TH.
    AmbientWeather,
    SolightTe44,
    AuriolHg06061,
    /// Oregon Scientific, version 1.
    OregonV1,
    /// Also sold as TFA 30.3211.02.
    Tx8300,
    WendoxW6726,
    AuriolAhfl,
    KedsumTh,
    /// E6016, which has a wind gauge, and E6018.
    EmosE601x,
    Acurite5n1,
    /// Also sold as Renkforce DM-7511.
    Bresser3ch,
    VaunoEn8822c,
    Bl999,
}

impl Sensor {
    pub const ALL: [Self; 26] = [
        Self::Infactory,
        Self::ThermoProTx4,
        Self::NexusTh,
        Self::GtWt02,
        Self::GtWt03,
        Self::Acurite606Tx,
        Self::Acurite609Txc,
        Self::Acurite986,
        Self::LacrosseTx,
        Self::Tx141ThBv2,
        Self::Oregon2,
        Self::Oregon3,
        Self::Acurite592Txr,
        Self::AmbientWeather,
        Self::SolightTe44,
        Self::AuriolHg06061,
        Self::OregonV1,
        Self::Tx8300,
        Self::WendoxW6726,
        Self::AuriolAhfl,
        Self::KedsumTh,
        Self::EmosE601x,
        Self::Acurite5n1,
        Self::Bresser3ch,
        Self::VaunoEn8822c,
        Self::Bl999,
    ];

    /// The name it has in files and on the screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Infactory => "inFactory-TH",
            Self::ThermoProTx4 => "ThermoPRO-TX4",
            Self::NexusTh => "Nexus-TH",
            Self::GtWt02 => "GT-WT02",
            Self::GtWt03 => "GT-WT03",
            Self::Acurite606Tx => "Acurite-606TX",
            Self::Acurite609Txc => "Acurite-609TXC",
            Self::Acurite986 => "Acurite-986",
            Self::LacrosseTx => "LaCrosse_TX",
            Self::Tx141ThBv2 => "TX141THBv2",
            Self::Oregon2 => "Oregon2",
            Self::Oregon3 => "Oregon3",
            Self::Acurite592Txr => "Acurite 592TXR",
            Self::AmbientWeather => "Ambient_Weather",
            Self::SolightTe44 => "Solight TE44",
            Self::AuriolHg06061 => "Auriol HG06061",
            Self::OregonV1 => "Oregon-v1",
            Self::Tx8300 => "TX8300",
            Self::WendoxW6726 => "Wendox W6726",
            Self::AuriolAhfl => "Auriol AHFL",
            Self::KedsumTh => "Kedsum-TH",
            Self::EmosE601x => "EMOS E601x",
            Self::Acurite5n1 => "Acurite 5n1",
            Self::Bresser3ch => "Bresser-3CH",
            Self::VaunoEn8822c => "Vauno-EN8822C",
            Self::Bl999 => "BL999",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sensor| sensor.name() == name)
    }

    /// How many bits a message has. For Oregon 2 and 3 it is the part that all their models have.
    pub const fn bits(self) -> &'static [u8] {
        match self {
            Self::WendoxW6726 => &[29],
            Self::Acurite606Tx | Self::Oregon2 | Self::Oregon3 | Self::OregonV1 => &[32],
            Self::NexusTh | Self::SolightTe44 | Self::Bl999 => &[36],
            Self::ThermoProTx4 | Self::GtWt02 | Self::AuriolHg06061 => &[37],
            Self::Bresser3ch => &[36, 40],
            Self::Infactory | Self::Acurite609Txc | Self::Acurite986 => &[40],
            // What the last bit of the longer one means is not known.
            Self::Tx141ThBv2 => &[40, 41],
            Self::GtWt03 => &[41],
            Self::AuriolAhfl | Self::KedsumTh | Self::VaunoEn8822c => &[42],
            Self::LacrosseTx => &[44],
            Self::AmbientWeather => &[48],
            Self::Acurite592Txr => &[56],
            Self::Acurite5n1 => &[64],
            Self::Tx8300 => &[72],
            Self::EmosE601x => &[120],
        }
    }
}
