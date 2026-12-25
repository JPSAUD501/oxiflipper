// SPDX-License-Identifier: GPL-3.0-only

//! Rav-Kav, for all of Israel.
//!
//! Metroflip reads the first contract and no other. Here all four are read, and the money belongs to the first.

use super::tree::Node;
use super::{File, Memory, Record, birthday, day};
use crate::bits::named;
use crate::{Currency, Date, Moment, Money, Time};

#[derive(Clone, Copy, Debug)]
pub struct RavKav<'a> {
    pub(super) memory: &'a Memory,
}

/// About the card and who has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Environment {
    pub version: u8,
    /// [`issuer`] has the name.
    pub issuer: u8,
    pub number: u32,
    pub issued: Date,
    pub ends: Date,
    /// Three bits, and nobody says what they mean.
    pub payment: u8,
    pub birthday: Option<Date>,
}

/// A ticket or a pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Contract {
    pub version: u8,
    pub starts: Date,
    pub ends: Option<Date>,
    /// [`issuer`] has the name.
    pub issuer: u8,
    pub tariff: u16,
    pub sold: Date,
    pub device: u16,
    pub sale: u16,
    /// The trips of it can have changes.
    pub has_changes: bool,
    pub restriction: Option<u8>,
    /// How long a trip can take, in minutes.
    pub minutes: Option<u16>,
}

/// A time that the card was held up to something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Event {
    pub version: u8,
    pub issuer: u8,
    /// The number of the contract that it was.
    pub contract: u8,
    pub area: u8,
    pub kind: u8,
    pub at: Moment,
    pub is_change: bool,
    /// When the trip began.
    pub first: Moment,
    pub place: Option<u16>,
    pub line: Option<u16>,
    pub stop: Option<u8>,
    pub vehicle: Option<u16>,
    pub fare: Option<u8>,
    pub paid: Option<Money>,
}

/// Who gives out the cards and runs the lines. Some of them are gone.
const ISSUERS: &[(u8, &str)] = &[
    (1, "Service Center (Postal Bank)"),
    (2, "Israel Railways"),
    (3, "Egged"),
    (4, "Egged Transport"),
    (5, "Dan"),
    (6, "NTT (United Bus Services Nazareth)"),
    (7, "NTT (Nazareth Travel & Tourism)"),
    (8, "GB Tours"),
    (9, "Omni Nazrin Express"),
    (10, "Eilot Regional Council"),
    (11, "Illit"),
    (14, "Nativ Express"),
    (15, "Metropoline"),
    (16, "Superbus"),
    (17, "Connex Veolia"),
    (18, "Kavim"),
    (19, "Metrodan"),
    (20, "Carmelit"),
    (21, "CityPass"),
    (22, "Tel Aviv Light Rail"),
    (23, "Galim (Narkis Gal)"),
    (24, "Golan Regional Council"),
    (25, "Afikim"),
    (30, "Dan North"),
    (31, "Dan South"),
    (32, "Dan Be'er Sheva"),
    (41, "East Jerusalem operators"),
    (42, "Jerusalem - Ramallah united"),
    (43, "Jerusalem - Mahane Shuafat"),
    (44, "Jerusalem - Anata united"),
    (45, "Jerusalem - Isawiya united"),
    (46, "Jabal Al Muhbar Ltd"),
    (47, "Jerusalem - Mount of Olives"),
    (48, "Abu-Tor Siluan bus company"),
    (49, "Jerusalem - Isawiya - Mahane Shuafat united"),
    (50, "South Jerusalem united"),
    (51, "Jerusalem - Sur Baher united"),
    (52, "Ras-al Amud Izriya - Abu-Dis"),
    (53, "Jerusalem - A. Swahra united"),
    (98, "Tel Aviv Service Taxi Lines 4, 2 and 5"),
    (240, "Service Center"),
    (250, "Israel Defence Forces"),
];

pub fn issuer(code: u8) -> Option<&'static str> {
    named(ISSUERS, code)
}

impl RavKav<'_> {
    /// The money on it.
    pub fn balance(&self) -> Option<Money> {
        let [high, middle, low, ..] = self.memory.first(File::Purse)?;
        Some(Currency::Shekel.of(i32::from_be_bytes([0, *high, *middle, *low])))
    }

    pub fn environment(&self) -> Option<Environment> {
        self.memory.first(File::Environment).map(Environment::new)
    }

    /// With their numbers.
    pub fn contracts(&self) -> impl Iterator<Item = (u8, Contract)> {
        self.memory.written(File::Contracts).map(|(number, record)| (number, Contract::new(record)))
    }

    /// The last one first.
    pub fn events(&self) -> impl Iterator<Item = Event> {
        self.memory.written(File::Events).map(|(_, record)| Event::new(record))
    }
}

#[derive(Clone, Copy)]
enum EnvironmentField {
    Version,
    Issuer,
    Number,
    Issued,
    Ends,
    Payment,
    Birthday,
}

const ENVIRONMENT: Node<EnvironmentField> = {
    use EnvironmentField::*;
    use Node::*;
    All(&[
        Field(Version, 3),
        // The country, which said what card this is.
        Skip(12),
        Field(Issuer, 8),
        Field(Number, 26),
        Field(Issued, 14),
        Field(Ends, 14),
        Field(Payment, 3),
        Field(Birthday, 32),
    ])
};

impl Environment {
    fn new(record: &Record) -> Self {
        let nothing = day(0);
        let mut environment =
            Self { version: 0, issuer: 0, number: 0, issued: nothing, ends: nothing, payment: 0, birthday: None };
        ENVIRONMENT.walk(record, |field, value| match field {
            EnvironmentField::Version => environment.version = value as u8,
            EnvironmentField::Issuer => environment.issuer = value as u8,
            EnvironmentField::Number => environment.number = value,
            EnvironmentField::Issued => environment.issued = day(value),
            EnvironmentField::Ends => environment.ends = day(value),
            EnvironmentField::Payment => environment.payment = value as u8,
            EnvironmentField::Birthday => environment.birthday = birthday(value),
        });
        environment
    }
}

#[derive(Clone, Copy)]
enum ContractField {
    Version,
    Starts,
    Issuer,
    Tariff,
    Sold,
    Device,
    Sale,
    HasChanges,
    Restriction,
    Duration,
    Ends,
}

const CONTRACT: Node<ContractField> = {
    use ContractField::*;
    use Node::*;
    All(&[
        Field(Version, 3),
        Field(Starts, 14),
        Field(Issuer, 8),
        Field(Tariff, 11),
        Field(Sold, 14),
        Field(Device, 12),
        Field(Sale, 10),
        Field(HasChanges, 1),
        Marked(&[
            Skip(5),
            Field(Restriction, 5),
            Field(Duration, 6),
            Field(Ends, 14),
            Skip(8),
            Skip(32),
            Skip(6),
            Skip(32),
            Skip(32),
        ]),
    ])
};

/// The restriction with which the time counts in steps of five minutes, and not of half an hour.
const SHORT: u8 = 16;

impl Contract {
    fn new(record: &Record) -> Self {
        let nothing = day(0);
        let mut contract = Self {
            version: 0,
            starts: nothing,
            ends: None,
            issuer: 0,
            tariff: 0,
            sold: nothing,
            device: 0,
            sale: 0,
            has_changes: false,
            restriction: None,
            minutes: None,
        };
        CONTRACT.walk(record, |field, value| match field {
            ContractField::Version => contract.version = value as u8,
            // All of its bits are turned around, so that the newest contract is the smallest number.
            ContractField::Starts => contract.starts = day(value ^ 0x3FFF),
            ContractField::Issuer => contract.issuer = value as u8,
            ContractField::Tariff => contract.tariff = value as u16,
            ContractField::Sold => contract.sold = day(value),
            ContractField::Device => contract.device = value as u16,
            ContractField::Sale => contract.sale = value as u16,
            ContractField::HasChanges => contract.has_changes = value != 0,
            ContractField::Restriction => contract.restriction = Some(value as u8),
            ContractField::Duration => {
                let step = if contract.restriction == Some(SHORT) { 5 } else { 30 };
                contract.minutes = Some(value as u16 * step);
            }
            ContractField::Ends => contract.ends = Some(day(value)),
        });
        contract
    }
}

#[derive(Clone, Copy)]
enum EventField {
    Version,
    Issuer,
    Contract,
    Area,
    Kind,
    At,
    IsChange,
    First,
    Place,
    Line,
    Stop,
    Vehicle,
    Fare,
    Paid,
}

const EVENT: Node<EventField> = {
    use EventField::*;
    use Node::*;
    All(&[
        Field(Version, 3),
        Field(Issuer, 8),
        Field(Contract, 4),
        Field(Area, 4),
        Field(Kind, 4),
        Field(At, 30),
        Field(IsChange, 1),
        Field(First, 30),
        Skip(32),
        Marked(&[Field(Place, 16), Field(Line, 16), Field(Stop, 8), Skip(12), Field(Vehicle, 14), Skip(4), Skip(8)]),
        Marked(&[All(&[Skip(10), Field(Fare, 8), Field(Paid, 16)]), Skip(32), Skip(32)]),
    ])
};

impl Event {
    fn new(record: &Record) -> Self {
        let midnight = Time { hour: 0, minute: 0, second: 0 };
        let start = Moment { date: day(0), time: midnight };
        let mut event = Self {
            version: 0,
            issuer: 0,
            contract: 0,
            area: 0,
            kind: 0,
            at: start,
            is_change: false,
            first: start,
            place: None,
            line: None,
            stop: None,
            vehicle: None,
            fare: None,
            paid: None,
        };
        EVENT.walk(record, |field, value| match field {
            EventField::Version => event.version = value as u8,
            EventField::Issuer => event.issuer = value as u8,
            EventField::Contract => event.contract = value as u8,
            EventField::Area => event.area = value as u8,
            EventField::Kind => event.kind = value as u8,
            EventField::At => event.at = start.plus(value.into()),
            EventField::IsChange => event.is_change = value != 0,
            EventField::First => event.first = start.plus(value.into()),
            EventField::Place => event.place = Some(value as u16),
            EventField::Line => event.line = Some(value as u16),
            EventField::Stop => event.stop = Some(value as u8),
            EventField::Vehicle => event.vehicle = Some(value as u16),
            EventField::Fare => event.fare = Some(value as u8),
            EventField::Paid => event.paid = Some(Currency::Shekel.of(value as i32)),
        });
        event
    }
}
