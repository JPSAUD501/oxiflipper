// SPDX-License-Identifier: GPL-3.0-only

//! Clipper, of San Francisco. The layout and the names are from Momentum's `clipper.c`, by Jeremy Cooper. Its author
//! guessed the stations Van Ness and Forest Hill of Muni.

use oxiflipper_desfire::Memory;

use super::{Id, file};
use crate::bits::{named, u16_at, u32_at};
use crate::{Currency, Date, Moment, Money, Time};

pub const CARD: Id = [0x90, 0x11, 0xF2];
pub const PHONE: Id = [0x91, 0x11, 0xF2];

/// What a reader needs: the money, which journeys come first, the number and the journeys.
pub const FILES: [u8; 4] = [MONEY, ORDER, IDENTITY, JOURNEYS];

const MONEY: u8 = 0x02;
const ORDER: u8 = 0x06;
const IDENTITY: u8 = 0x08;
const JOURNEYS: u8 = 0x0E;

const SIZE_OF_JOURNEY: usize = 0x20;
/// Marks a place without a journey in the list that has their order.
const NO_JOURNEY: u8 = 0xFF;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clipper<'a> {
    pub is_phone: bool,
    pub serial: u32,
    /// Below zero is possible, because a ride may cost more than what is left.
    pub balance: Money,
    /// None is a card that was never used.
    pub updated: Option<Moment>,
    /// The machine that did it.
    pub terminal: u16,
    pub transaction: u16,
    pub counter: u16,
    order: &'a [u8],
    journeys: &'a [u8],
}

/// All times are those of a clock in San Francisco. Momentum shows them as they are on the card, 7 or 8 hours later.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Journey {
    pub agency: Agency,
    pub fare: Money,
    pub vehicle: Option<u16>,
    pub on: Stop,
    pub on_at: Moment,
    /// None is when nobody held the card up at the end, as on a bus.
    pub off: Option<(Stop, Moment)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agency {
    AcTransit,
    Bart,
    Caltrain,
    CountyConnection,
    GoldenGateTransit,
    SamTrans,
    SantaClara,
    Muni,
    GoldenGateFerry,
    BayFerry,
    Other(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    Station(&'static str),
    /// Somewhere on a street, on a bus or a tram.
    Street,
    /// Caltrain only has the number of the zone.
    Zone(u8),
    Unknown(u16),
}

impl<'a> Clipper<'a> {
    pub fn new(memory: &'a Memory<'_>) -> Option<Self> {
        let id = [CARD, PHONE].into_iter().find(|id| memory.application(*id).is_some())?;
        let read = |number| file(memory, id, number);
        let identity = read(IDENTITY)?;
        let money = read(MONEY)?.first_chunk::<32>()?;
        Some(Self {
            is_phone: id == PHONE,
            serial: u32_at(identity, 1)?,
            balance: dollars(money, 0x12)?,
            updated: moment(money, 0x04),
            terminal: u16_at(money, 0x08)?,
            transaction: u16_at(money, 0x10)?,
            counter: u16_at(money, 0x02)?,
            order: read(ORDER)?.get(..16)?,
            journeys: read(JOURNEYS)?.get(..512)?,
        })
    }

    /// With the last one first.
    pub fn journeys(&self) -> impl Iterator<Item = Journey> + Clone + use<'a> {
        let journeys = self.journeys;
        self.order.iter().take_while(|at| **at != NO_JOURNEY).map_while(move |at| {
            let start = usize::from(*at) * SIZE_OF_JOURNEY;
            Journey::new(journeys.get(start..start + SIZE_OF_JOURNEY)?)
        })
    }
}

impl Journey {
    fn new(bytes: &[u8]) -> Option<Self> {
        let agency = u16_at(bytes, 0x02).filter(|agency| bytes[0] == 0x10 && *agency != 0)?;
        let agency = Agency::of(agency);
        let off_at = moment(bytes, 0x10);
        Some(Self {
            agency,
            fare: dollars(bytes, 0x06)?,
            vehicle: u16_at(bytes, 0x0A).filter(|vehicle| *vehicle != 0),
            on: agency.stop(u16_at(bytes, 0x14)?),
            on_at: moment(bytes, 0x0C)?,
            off: off_at.and_then(|at| Some((agency.stop(u16_at(bytes, 0x16)?), at))),
        })
    }
}

fn dollars(bytes: &[u8], at: usize) -> Option<Money> {
    Some(Currency::UsDollar.of(u16_at(bytes, at)?.cast_signed().into()))
}

/// Seconds since 1900, in Greenwich. Zero is never.
fn moment(bytes: &[u8], at: usize) -> Option<Moment> {
    const START: Moment = Moment { date: Date::start_of(1900), time: Time { hour: 0, minute: 0, second: 0 } };
    let seconds = u32_at(bytes, at).filter(|seconds| *seconds != 0)?;
    Some(START.plus(seconds.into()).in_california())
}

impl Agency {
    fn of(code: u16) -> Self {
        match code {
            0x01 => Self::AcTransit,
            0x04 => Self::Bart,
            0x06 => Self::Caltrain,
            0x08 => Self::CountyConnection,
            0x0B => Self::GoldenGateTransit,
            0x0F => Self::SamTrans,
            0x11 => Self::SantaClara,
            0x12 => Self::Muni,
            0x19 => Self::GoldenGateFerry,
            0x1B => Self::BayFerry,
            _ => Self::Other(code),
        }
    }

    /// The name that is on its vehicles.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::AcTransit => "AC Transit",
            Self::Bart => "BART",
            Self::Caltrain => "Caltrain",
            Self::CountyConnection => "CCTA",
            Self::GoldenGateTransit => "GGT",
            Self::SamTrans => "SamTrans",
            Self::SantaClara => "VTA",
            Self::Muni => "Muni",
            Self::GoldenGateFerry => "GG Ferry",
            Self::BayFerry => "SF Bay Ferry",
            Self::Other(_) => return None,
        })
    }

    fn stop(self, code: u16) -> Stop {
        let station = match (self, code) {
            (Self::AcTransit | Self::Muni, 0) => return Stop::Street,
            (Self::Caltrain, 1..=6) => return Stop::Zone(code as u8),
            // They are numbered without a hole from 1 on.
            (Self::Bart, _) => usize::from(code).checked_sub(1).and_then(|at| BART.get(at)).copied(),
            (Self::Muni, _) => named(&MUNI, code),
            _ => None,
        };
        station.map_or(Stop::Unknown(code), Stop::Station)
    }
}

const BART: [&str; 48] = [
    "Colma",
    "Daly City",
    "Balboa Park",
    "Glen Park",
    "24th St Mission",
    "16th St Mission",
    "Civic Center/UN Plaza",
    "Powell St",
    "Montgomery St",
    "Embarcadero",
    "West Oakland",
    "12th St/Oakland City Center",
    "19th St/Oakland",
    "MacArthur",
    "Rockridge",
    "Orinda",
    "Lafayette",
    "Walnut Creek",
    "Pleasant Hill/Contra Costa Centre",
    "Concord",
    "North Concord/Martinez",
    "Pittsburg/Bay Point",
    "Ashby",
    "Downtown Berkeley",
    "North Berkeley",
    "El Cerrito Plaza",
    "El Cerrito Del Norte",
    "Richmond",
    "Lake Merritt",
    "Fruitvale",
    "Coliseum",
    "San Leandro",
    "Bay Fair",
    "Hayward",
    "South Hayward",
    "Union City",
    "Fremont",
    "Castro Valley",
    "Dublin/Pleasanton",
    "South San Francisco",
    "San Bruno",
    "SFO Airport",
    "Millbrae",
    "West Dublin/Pleasanton",
    "OAK Airport",
    "Warm Springs/South Fremont",
    "Milpitas",
    "Berryessa/North San Jose",
];

const MUNI: [(u16, &str); 12] = [
    (0x05, "Embarcadero"),
    (0x06, "Montgomery"),
    (0x07, "Powell"),
    (0x08, "Civic Center"),
    (0x09, "Van Ness"),
    (0x0A, "Church"),
    (0x0B, "Castro"),
    (0x0C, "Forest Hill"),
    (0x0D, "West Portal"),
    (0x19, "Union Square/Market Street"),
    (0x1A, "Chinatown - Rose Pak"),
    (0x1B, "Yerba Buena/Moscone"),
];
