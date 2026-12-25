// SPDX-License-Identifier: GPL-3.0-only

//! The paper tickets of 21 French cities, which follow the standard Intertic. luu176 and gentilkiwi worked them out for
//! Metroflip's `intertic.c`.
//!
//! Metroflip says that it reads the products 0x11 and 0x19, and reads only the second. A ticket of a city that is not on
//! its list makes it stop. Here both are read, and of a city that is not known only that is missing which it calls its own.

use oxiflipper_st25tb::{Memory, Place};

use crate::bits::bits;
use crate::{Date, Moment, Time};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Intertic {
    /// The number of the authority, of which the digits are decimal.
    pub authority: u16,
    pub provider: u8,
    pub version: u8,
    pub ends: Date,
    pub trips_left: u32,
    /// The last use first.
    pub uses: [Use; 2],
    /// None is a city that nobody told Metroflip about.
    pub city: Option<&'static City>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct City {
    pub name: &'static str,
    pub network: &'static str,
    /// Who runs it.
    pub operator: Option<&'static str>,
    layout: Layout,
}

/// The bits are different from city to city, and only the date and the time are where they are for all.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Use {
    pub at: Option<Moment>,
    /// When the ticket was held up first, of those times that count as one trip.
    pub first: Option<Time>,
    pub passengers: Option<u8>,
    pub count: Option<u8>,
    pub nature: Option<Nature>,
    pub kind: Option<u8>,
    pub vehicle: Option<u16>,
    pub line: Option<u16>,
    pub direction: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nature {
    UrbanBus,
    Tram,
    Other(u8),
}

/// The names that Metroflip has for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Layout {
    One,
    OneOne,
    OneTwo,
    Two,
    Three,
    Four,
}

const FRANCE: u64 = 0x250;

const fn city(name: &'static str, network: &'static str, operator: Option<&'static str>, layout: Layout) -> City {
    City { name, network, operator, layout }
}

/// By authority and provider.
#[rustfmt::skip]
static CITIES: [((u16, u8), City); 21] = [
    ((0x000, 5), city("Lille", "Ilévia", Some("Keolis"), Layout::OneOne)),
    ((0x000, 7), city("Lens-Béthune", "Tadao", Some("Transdev"), Layout::OneOne)),
    ((0x006, 1), city("Amiens", "Ametis", Some("Keolis"), Layout::One)),
    ((0x008, 15), city("Angoulême", "STGA", None, Layout::OneOne)),
    ((0x021, 1), city("Bordeaux", "TBM", Some("Keolis"), Layout::OneOne)),
    ((0x057, 1), city("Lyon", "TCL", Some("Keolis"), Layout::One)),
    ((0x072, 1), city("Tours", "filbleu", Some("Keolis"), Layout::OneOne)),
    ((0x078, 4), city("Reims", "Citura", Some("Transdev"), Layout::OneTwo)),
    ((0x091, 1), city("Strasbourg", "CTS", None, Layout::Four)),
    ((0x502, 83), city("Annecy", "Sibra", None, Layout::Two)),
    ((0x502, 10), city("Clermont-Ferrand", "T2C", None, Layout::One)),
    ((0x907, 1), city("Dijon", "Divia", Some("Keolis"), Layout::One)),
    ((0x908, 1), city("Rennes", "STAR", Some("Keolis"), Layout::Two)),
    ((0x908, 8), city("Saint-Malo", "MAT", Some("RATP"), Layout::OneOne)),
    ((0x911, 5), city("Besançon", "Ginko", Some("Keolis"), Layout::One)),
    ((0x912, 3), city("Le Havre", "Lia", Some("Transdev"), Layout::OneOne)),
    ((0x912, 35), city("Cherbourg-en-Cotentin", "Cap Cotentin", Some("Transdev"), Layout::One)),
    ((0x913, 3), city("Nîmes", "Tango", Some("Transdev"), Layout::Three)),
    ((0x915, 1), city("Metz", "Le Met'", Some("TAMM"), Layout::One)),
    ((0x917, 4), city("Angers", "Irigo", Some("RATP"), Layout::OneTwo)),
    ((0x917, 7), city("Saint-Nazaire", "Stran", None, Layout::One)),
];

/// Where a ticket is from, by its numbers.
pub fn city_of(authority: u16, provider: u8) -> Option<&'static City> {
    CITIES.iter().find(|(key, _)| *key == (authority, provider)).map(|(_, city)| city)
}

impl Intertic {
    pub fn new(memory: &Memory) -> Option<Self> {
        let mut bytes = [0; 64];
        for (number, bytes) in (0..).zip(bytes.as_chunks_mut::<4>().0) {
            let mut block = memory.get(Place::Block(number))?;
            block.reverse();
            bytes.copy_from_slice(&block);
        }
        // What was sold, and the two uses. In one product the first of them goes on after the counter, and what was sold
        // goes on at the beginning of the ticket.
        let mut sold = [0; 11];
        let mut first = [0; 20];
        let second = match bits(&bytes, 27, 5) {
            0x10 => {
                sold[..8].copy_from_slice(&bytes[4..12]);
                sold[8..].copy_from_slice(&bytes[..3]);
                first[..8].copy_from_slice(&bytes[12..20]);
                first[8..].copy_from_slice(&bytes[28..40]);
                &bytes[40..60]
            }
            0x11 | 0x19 => {
                sold.copy_from_slice(&bytes[4..15]);
                first[..16].copy_from_slice(&bytes[28..44]);
                &bytes[44..60]
            }
            _ => return None,
        };
        if bits(&sold, 0, 12) != FRANCE {
            return None;
        }
        let authority = bits(&sold, 12, 12) as u16;
        let provider = bits(&sold, 30, 8) as u8;
        let ends = Date::start_of(1997).plus(bits(&sold, 54, 14) as i32);
        let city = city_of(authority, provider);
        let mut uses = [&first[..], second].map(|bytes| Use::new(bytes, ends, city.map(|city| city.layout)));
        if bytes[27] & 1 != 0 {
            uses.reverse();
        }
        Some(Self {
            authority,
            provider,
            version: bits(&sold, 24, 6) as u8,
            ends,
            trips_left: bits(&bytes, 21 * 8, 24) as u32,
            uses,
            city,
        })
    }
}

impl Use {
    fn new(bytes: &[u8], ends: Date, layout: Option<Layout>) -> Self {
        let small = |at, count| Some(bits(bytes, at, count) as u8);
        let number = |at, count| Some(bits(bytes, at, count) as u16);
        let time = |at| Time::of_minutes(bits(bytes, at, 11) as u16);
        let date = ends.plus(-(bits(bytes, 0, 10) as i32));
        let unknown = Self {
            at: time(10).map(|time| Moment { date, time }),
            first: None,
            passengers: None,
            count: None,
            nature: None,
            kind: None,
            vehicle: None,
            line: None,
            direction: None,
        };
        match layout {
            None => unknown,
            Some(Layout::One) => Self { first: time(86), ..unknown },
            Some(Layout::Three) => Self { first: time(48), ..unknown },
            Some(Layout::Four) => Self { first: time(84), ..unknown },
            // Only the cities of the next layout have a nature that somebody knows the meaning of.
            Some(Layout::OneOne) => Self {
                nature: small(29, 5).map(Nature::Other),
                kind: small(34, 5),
                vehicle: number(50, 16),
                line: number(66, 14),
                direction: small(80, 2),
                passengers: small(82, 4),
                first: time(86),
                ..unknown
            },
            Some(Layout::OneTwo) => Self {
                count: small(21, 6),
                nature: small(30, 4).map(|nature| match nature {
                    4 => Nature::UrbanBus,
                    1 => Nature::Tram,
                    nature => Nature::Other(nature),
                }),
                kind: small(34, 4),
                vehicle: number(49, 16),
                line: number(65, 14),
                direction: small(79, 2),
                passengers: small(81, 4),
                first: time(85),
                ..unknown
            },
            Some(Layout::Two) => Self {
                nature: small(29, 5).map(Nature::Other),
                kind: small(34, 5),
                line: number(50, 14),
                direction: small(64, 2),
                passengers: small(66, 4),
                first: time(70),
                ..unknown
            },
        }
    }
}
