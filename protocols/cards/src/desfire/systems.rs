// SPDX-License-Identifier: GPL-3.0-only

//! Which system of transport a DESFire card belongs to, from the numbers of its applications.
//!
//! The list is that of Metroflip's `desfire.c`. It has 89 numbers in about 4 KB, and can live on the card.

use oxiflipper_desfire::Memory;

use super::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct System {
    pub application: Id,
    /// The city, as the code of its airport, and the name of the card. More than one when they share the number.
    pub name: &'static str,
    /// Who runs it.
    pub company: &'static str,
    /// Whether nobody reads more than this without a key.
    pub is_locked: bool,
}

/// Every system that the card may be of, in the order of the list. Some systems share a number, so there can be more
/// than one, and none of them is more likely than the others.
pub fn systems<'a>(memory: &'a Memory<'_>) -> impl Iterator<Item = &'static System> + use<'a> {
    SYSTEMS.iter().filter(|system| memory.application(system.application).is_some())
}

const fn system(application: u32, name: &'static str, company: &'static str, is_locked: bool) -> System {
    let [_, high, middle, low] = application.to_be_bytes();
    System { application: [high, middle, low], name, company, is_locked }
}

/// All that somebody knows.
pub static SYSTEMS: [System; 89] = [
    system(0x00_0001, "MAD TTP / MNL beep", "CRTM / AFPI", true),
    system(0x00_0002, "MNL beep", "AFPI", true),
    system(0x00_0003, "MNL beep", "AFPI", true),
    system(0x00_0004, "MNL beep", "AFPI", true),
    system(0x00_11F2, "myki", "TV", false),
    system(0x00_2000, "YYZ Presto", "Metrolinx", true),
    system(0x00_4048, "GDL Mi Movilidad", "SITEUR", true),
    system(0x00_4055, "AUK AT HOP", "Auckland Transport", true),
    system(0x00_4063, "DOH Travel Pass", "Qatar Rail", true),
    system(0x00_4078, "nol", "RTA", false),
    system(0x00_8057, "NORTIC", "NRPA", true),
    system(
        0x01_0000,
        "Breeze / Compass / EASY / FREEDOM / Urbana",
        "MARTA / TransLink / MIA County / PATCO / LPP",
        true,
    ),
    system(0x01_2340, "ECN motion", "MoTCW", true),
    system(0x01_2350, "ECN motion", "MoTCW", true),
    system(0x01_2360, "ECN motion", "MoTCW", true),
    system(0x01_8057, "NORTIC", "NRPA", true),
    system(0x01_12F2, "Tap-N-Go / peggo", "GBMT / YWG Transit", true),
    system(0x01_4D44, "DEL DMTC", "DMRCL", true),
    system(0x02_0000, "LJU Urbana", "LPP", true),
    system(0x02_12F2, "GRB Tap-N-Go", "GBM Transit", true),
    system(0x02_4D44, "DEL DMTC", "DMRCL", true),
    system(0x03_4D44, "DEL DMTC", "DMRCL", true),
    system(0x04_4D44, "DEL DMTC", "DMRCL", true),
    system(0x05_0000, "BCN T-mobilitat / LJU Urbana", "TMB / LPP", true),
    system(0x05_4D44, "DEL DMTC", "DMRCL", true),
    system(0x06_4D44, "DEL DMTC", "DMRCL", true),
    system(0x07_4D44, "DEL DMTC", "DMRCL", true),
    system(0x11_01F4, "ITSO", "ITSO (UK)", false),
    system(0x11_20EF, "HEL HSL", "HRT", true),
    system(0x12_01F4, "ITSO", "ITSO (UK)", false),
    system(0x13_01F4, "ITSO", "ITSO (UK)", false),
    system(0x14_01F4, "ITSO", "ITSO (UK)", false),
    system(0x16_02A0, "ITSO", "ITSO (UK)", false),
    system(0x17_1108, "MNL TRIPKO", "JourneyTech", true),
    system(0x22_7508, "Umo", "Cubic", true),
    system(0x30_10F2, "SEA ORCA", "ORCA", true),
    system(0x31_4553, "Opal", "Opal", false),
    system(0x31_5441, "ATH ATH.ENA", "OASA", true),
    system(0x31_594F, "LHR Oyster", "TfL", true),
    system(0x40_12F2, "Connect (SMF)", "SACOG", true),
    system(0x42_2201, "IST Istanbulkart", "BELBIM", true),
    system(0x42_2204, "IST Istanbulkart", "BELBIM", true),
    system(0x42_2205, "IST Istanbulkart", "BELBIM", true),
    system(0x42_2206, "IST Istanbulkart", "BELBIM", true),
    system(0x42_5301, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5302, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5303, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5304, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5305, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5306, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5307, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5308, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_5309, "BKK MRT SVC / BKK Rabbit", "BEM / BTS", true),
    system(0x42_530A, "BKK MRT SVC", "BEM", true),
    system(0x42_530B, "BKK MRT SVC", "BEM", true),
    system(0x42_530C, "BKK MRT SVC", "BEM", true),
    system(0x42_530D, "BKK MRT SVC", "BEM", true),
    system(0x42_530E, "BKK MRT SVC", "BEM", true),
    system(0x42_530F, "BKK MRT SVC", "BEM", true),
    system(0x42_5310, "BKK MRT SVC", "BEM", true),
    system(0x42_5311, "BKK MRT SVC", "BEM", true),
    system(0x50_10F2, "CHC Metrocard", "ECan", true),
    system(0x50_11F2, "PRG Litacka", "Haguess", true),
    system(0x60_13F2, "HNL HOLO", "Honolulu County", true),
    system(0x7A_007A, "LAS TAP & GO", "RTC", true),
    system(0x7D_23A4, "Umo", "Cubic", true),
    system(0x80_5BC6, "Umo", "Cubic", true),
    system(0x8E_7F67, "Umo", "Cubic", true),
    system(0x81_13F2, "ORD Ventra", "CTA", true),
    system(0x90_11F2, "Clipper", "Clipper", false),
    system(0x90_13F2, "DUD Bee", "Otago RC", true),
    system(0x91_11F2, "Clipper", "Clipper", false),
    system(0xA0_12F2, "BDL Go CT", "CTtransit", true),
    system(0xA0_13F2, "PVD Wave", "RIPTA", true),
    system(0xAF_1122, "DUB Leap (DUB)", "TFI", true),
    system(0xB0_06F2, "ADL metroCARD", "Adelaide Metro", true),
    system(0xB5_2C99, "Umo", "Cubic", true),
    system(0xCA_3490, "SOF City Card", "UMC", true),
    system(0xCC_00CC, "CMH Smartcard", "COTA", true),
    system(0xD0_00D0, "DAY Tapp Pay", "RTA", true),
    system(0xDD_00DD, "DEN MyRide", "RTD", true),
    system(0xD0_01F0, "VIT BAT", "Euskotren", true),
    system(0xE0_10F2, "PDX Hop Fastpass", "TriMet", true),
    system(0xF0_0000, "JFK OMNY", "MTA", true),
    system(0xF0_10F2, "myki", "TV", false),
    system(0xF1_8301, "WRO URBANCARD", "UTS", true),
    system(0xF1_8302, "WRO URBANCARD", "UTS", true),
    system(0xF1_8303, "WRO URBANCARD", "UTS", true),
    system(0xFF_30FF, "YYZ Presto", "Metrolinx", true),
];
