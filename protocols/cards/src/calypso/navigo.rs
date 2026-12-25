// SPDX-License-Identifier: GPL-3.0-only

//! Navigo, of Paris and all around it. Its records follow Intercode, the French standard for cards of transport.
//!
//! The stations are [on the card](crate::lists), and [`Event::place`] is what finds them there.

use super::tree::Node;
use super::{File, Memory, Record, day};
use crate::bits::{bits, named};
use crate::{Currency, Date, Moment, Money, Time};

#[derive(Clone, Copy, Debug)]
pub struct Navigo<'a> {
    pub(super) memory: &'a Memory,
}

/// About the card and who has it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Environment {
    /// Of Intercode: the first number is 1 or 2 for the cards that there are.
    pub version: (u8, u8),
    pub ends: Option<Date>,
    pub holder: Option<Holder>,
    /// What the card is sold as.
    pub product: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Holder {
    pub kind: HolderKind,
    /// The card belongs to an organization.
    pub is_linked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HolderKind {
    Anonymous,
    Identified,
    Personalized,
    OfNetwork,
}

/// A ticket or a pass.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Contract {
    /// [`tariff`] has its name.
    pub tariff: Option<u16>,
    pub serial: Option<u32>,
    pub payment: Option<Payment>,
    pub price: Option<Money>,
    pub starts: Option<Date>,
    pub ends: Option<Date>,
    pub zones: Option<Zones>,
    pub trips: Option<Trips>,
    pub sold: Option<Date>,
    /// [`provider`] has the name.
    pub seller: Option<u8>,
    /// The machine that sold it.
    pub device: Option<u16>,
    pub status: Option<Status>,
    pub authenticator: Option<u16>,
}

/// The zones around Paris, with zone 1 in the last bit.
///
/// Metroflip says so in a comment and then takes them the other way around, so that zones 1 to 3 are 3 to 5 there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Zones(u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trips {
    pub left: u8,
    /// How many were bought the last time.
    pub loaded: u8,
    /// How the counter is written.
    pub structure: u8,
    /// When the last trip began, in quarters of an hour. Metroflip does not say from when on.
    pub began: u32,
}

/// A time that the card was held up to something.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Event {
    pub transport: Option<Transport>,
    pub action: Option<Action>,
    pub result: Option<Outcome>,
    pub provider: Option<u8>,
    pub place: Option<Place>,
    pub gate: Option<u8>,
    /// See [`device`](Self::device) and [`door`](Self::door).
    device: Option<u16>,
    /// See [`line`](Self::line).
    line: Option<u16>,
    pub mission: Option<u16>,
    pub vehicle: Option<u16>,
    /// The number of the contract that it was, which starts at 1.
    pub contract: Option<u8>,
    pub at: Option<Moment>,
}

/// The numbers of a stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub group: u8,
    pub station: u8,
    pub part: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    /// The number 3 bis of the metro.
    ThreeBis,
    Rer(char),
    Tram(&'static str),
    Number(u16),
}

/// Of a bus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Door {
    pub number: u8,
    pub is_left: bool,
}

codes! {
    Transport: u8 {
        UrbanBus = 1,
        InterurbanBus = 2,
        Metro = 3,
        Tram = 4,
        CommuterTrain = 5,
        Ship = 6,
        Toll = 7,
        Parking = 8,
        Taxi = 9,
        HighSpeedTrain = 10,
        RuralBus = 11,
        ExpressCommuterTrain = 12,
        ParaTransit = 13,
        SelfDriveVehicle = 14,
        Coach = 15,
    }
}

codes! {
    Action: u8 {
        /// The first one of a trip.
        Entry = 0x1,
        Exit = 0x2,
        Validation = 0x3,
        Inspection = 0x4,
        Test = 0x5,
        EntryAtChange = 0x6,
        ExitAtChange = 0x7,
        Canceled = 0x9,
        EntryFromStreet = 0xA,
        ExitToStreet = 0xB,
        Sale = 0xD,
        Invalidation = 0xF,
    }
}

codes! {
    Outcome: u8 {
        Good = 0x00,
        TransferOrDysfunction = 0x07,
        DisabledForFraud = 0x08,
        DisabledForMoneyFraud = 0x09,
        CannotInvalidate = 0x0A,
        SecondEntry = 0x30,
        WrongZone = 0x31,
        Expired = 0x32,
        SecondExit = 0x33,
    }
}

codes! {
    Payment: u16 {
        /// Apple Pay or Google Pay.
        Phone = 0x30,
        /// A debit card of the PME kind.
        Debit = 0x80,
        Cash = 0x90,
        MobilityCheck = 0xA0,
        Check = 0xA4,
        VacationCheck = 0xA5,
        Card = 0xB3,
        Telepayment = 0xB7,
        Remote = 0xD0,
        Voucher = 0xD7,
        DiscountVoucher = 0xD9,
    }
}

codes! {
    Status: u8 {
        NeverUsed = 0x00,
        Used = 0x01,
        ToBeRenewed = 0x03,
        NotValidable = 0x0D,
        Blocked = 0x13,
        Suspended = 0x3F,
        Invalid = 0x58,
        Refunded = 0x7F,
        Erasable = 0xFF,
    }
}

const PROVIDERS: &[(u8, &str)] = &[
    (SNCF, "SNCF"),
    (3, "RATP"),
    (4, "Île-de-France Mobilités"),
    (8, "ORA"),
    (10, "Île-de-France Mobilités"),
    (115, "CSO (Veolia)"),
    (116, "R'Bus (Veolia)"),
    (156, "Phébus"),
    (175, "RATP (Veolia Transport Nanterre)"),
];
const SNCF: u8 = 2;

const TARIFFS: &[(u16, &str)] = &[
    (0x0000, "Navigo Mois"),
    (0x0001, "Navigo Semaine"),
    (0x0002, "Navigo Annuel"),
    (0x0003, "Navigo Jour"),
    (0x0004, "Imagine R Junior"),
    (0x0005, "Imagine R Étudiant"),
    (0x000D, "Navigo Jeunes Week-end"),
    (0x0015, "Paris Visite"),
    (0x1000, "Navigo Liberté+"),
    (0x4000, "Navigo Mois 75%"),
    (0x4001, "Navigo Semaine 75%"),
    (0x4015, "Paris Visite (Enfant)"),
    (0x5000, "Tickets T+"),
    (0x5004, "Tickets OrlyBus"),
    (0x5005, "Tickets RoissyBus"),
    (0x5006, "Bus-Tram"),
    (0x5008, "Metro-Train-RER"),
    (0x500B, "Paris <> Aéroports"),
    (0x5010, "Tickets T+ (Réduit)"),
    (0x5016, "Bus-Tram (Réduit)"),
    (0x5018, "Metro-Train-RER (Réduit)"),
    (0x501B, "Paris <> Aéroports (Réduit)"),
    (0x8003, "Navigo Solidarité Gratuit"),
];

/// The parts of the network of trains, by the first digit of the group of a station.
const SECTORS: [&str; 7] =
    ["Intramuros", "RATP", "Est", "Saint-Lazare", "Sud-Est + Austerlitz", "Nord", "Montparnasse"];

/// Who runs a line.
pub fn provider(code: u8) -> Option<&'static str> {
    named(PROVIDERS, code)
}

/// What a ticket is sold as.
pub fn tariff(code: u16) -> Option<&'static str> {
    named(TARIFFS, code)
}

impl Navigo<'_> {
    pub fn environment(&self) -> Option<Environment> {
        self.memory.first(File::Environment).map(Environment::new)
    }

    /// With their numbers, by which an [`Event`] names them.
    pub fn contracts(&self) -> impl Iterator<Item = (u8, Contract)> {
        let counters = self.memory.first(File::Counters);
        self.memory
            .written(File::Contracts)
            .map(move |(number, record)| (number, Contract::new(record, number, counters)))
    }

    /// The last one first.
    pub fn events(&self) -> impl Iterator<Item = Event> {
        self.memory.written(File::Events).map(|(_, record)| Event::new(record))
    }

    /// Those that were not just a trip, such as an inspection.
    pub fn special_events(&self) -> impl Iterator<Item = Event> {
        self.memory.written(File::SpecialEvents).map(|(_, record)| Event::new(record))
    }
}

#[derive(Clone, Copy)]
enum EnvironmentField {
    Version,
    Ends,
    Holder,
    Product,
}

const PROFILE: Node<EnvironmentField> = Node::Marked(&[Node::Skip(24), Node::Skip(8), Node::Skip(14)]);
const ENVIRONMENT: Node<EnvironmentField> = {
    use EnvironmentField::*;
    use Node::*;
    All(&[
        Field(Version, 6),
        Marked(&[Skip(24), Skip(8), Field(Ends, 14), Skip(11), Skip(16), Skip(32), Skip(1)]),
        Marked(&[
            Marked(&[Skip(85), Skip(85)]),
            Marked(&[Skip(32), Skip(115)]),
            Skip(85),
            Skip(32),
            Skip(24),
            Skip(32),
            // Metroflip takes the count for marks, which is the same as long as there is one.
            Times(4, &PROFILE),
            Marked(&[
                Field(Holder, 4),
                Skip(4),
                Skip(17),
                Field(Product, 6),
                Skip(17),
                Skip(17),
                Skip(16),
                Skip(16),
                Skip(14),
                Skip(14),
                Skip(14),
                Skip(14),
            ]),
        ]),
    ])
};

impl Environment {
    fn new(record: &Record) -> Self {
        let mut environment = Self::default();
        ENVIRONMENT.walk(record, |field, value| match field {
            EnvironmentField::Version => environment.version = ((value >> 3) as u8 + 1, (value & 7) as u8),
            EnvironmentField::Ends => environment.ends = Some(day(value)),
            EnvironmentField::Holder => {
                let kind = match value & 3 {
                    0 => HolderKind::Anonymous,
                    1 => HolderKind::Identified,
                    2 => HolderKind::Personalized,
                    _ => HolderKind::OfNetwork,
                };
                environment.holder = Some(Holder { kind, is_linked: value & 4 != 0 });
            }
            EnvironmentField::Product => environment.product = Some(value as u8),
        });
        environment
    }
}

#[derive(Clone, Copy)]
enum ContractField {
    Tariff,
    Serial,
    Payment,
    Price,
    Starts,
    Ends,
    Zones,
    Trips,
    Sold,
    Seller,
    Device,
    Status,
    Authenticator,
}

const CONTRACT: Node<ContractField> = {
    use ContractField::*;
    use Node::*;
    Marked(&[
        Skip(24),
        Skip(8),
        Field(Tariff, 16),
        Field(Serial, 32),
        Marked(&[Skip(6), Skip(32)]),
        Marked(&[Skip(8), Skip(8)]),
        Skip(6),
        Skip(32),
        Field(Payment, 11),
        Skip(16),
        Field(Price, 16),
        Skip(16),
        Marked(&[Skip(11), Skip(11), Skip(8), Skip(8), Skip(8), Skip(16), Skip(16)]),
        Marked(&[
            Field(Starts, 14),
            Skip(11),
            Field(Ends, 14),
            Skip(11),
            Skip(8),
            Skip(14),
            Field(Zones, 8),
            Field(Trips, 16),
            Skip(16),
        ]),
        Marked(&[Skip(16), Skip(16), Skip(16), Skip(8), Skip(16), Skip(16), Skip(16), Skip(8)]),
        Marked(&[Field(Sold, 14), Skip(11), Field(Seller, 8), Field(Device, 16)]),
        Field(Status, 8),
        Skip(16),
        Field(Authenticator, 16),
        Skip(0),
    ])
};

/// How many bits the counter of a contract has.
const COUNTER: usize = 24;

impl Contract {
    fn new(record: &Record, number: u8, counters: Option<&Record>) -> Self {
        let mut contract = Self::default();
        CONTRACT.walk(record, |field, value| match field {
            ContractField::Tariff => contract.tariff = Some(value as u16),
            ContractField::Serial => contract.serial = Some(value),
            ContractField::Payment => contract.payment = Some(Payment::of(value as u16)),
            ContractField::Price => contract.price = Some(Currency::Euro.of(value as i32)),
            ContractField::Starts => contract.starts = Some(day(value)),
            ContractField::Ends => contract.ends = Some(day(value)),
            ContractField::Zones => contract.zones = Some(Zones(value as u8 & 0x1F)),
            ContractField::Trips => {
                contract.trips = counters.map(|counters| {
                    let at = usize::from(number - 1) * COUNTER;
                    Trips {
                        left: bits(counters, at, 6) as u8,
                        loaded: value as u8,
                        structure: (value >> 11) as u8,
                        began: bits(counters, at + 6, 18) as u32,
                    }
                });
            }
            ContractField::Sold => contract.sold = Some(day(value)),
            ContractField::Seller => contract.seller = Some(value as u8),
            ContractField::Device => contract.device = Some(value as u16),
            ContractField::Status => contract.status = Some(Status::of(value as u8)),
            ContractField::Authenticator => contract.authenticator = Some(value as u16),
        });
        contract
    }
}

impl Zones {
    /// Those that the contract is good for, from 1 to 5.
    pub fn all(self) -> impl Iterator<Item = u8> {
        (1..=5).filter(move |zone| self.0 >> (zone - 1) & 1 != 0)
    }
}

#[derive(Clone, Copy)]
enum EventField {
    Day,
    Minute,
    Code,
    Outcome,
    Provider,
    Place,
    Gate,
    Device,
    Line,
    Mission,
    Vehicle,
    Contract,
}

const EVENT: Node<EventField> = {
    use EventField::*;
    use Node::*;
    All(&[
        Field(Day, 14),
        Field(Minute, 11),
        Marked(&[
            Skip(8),
            Skip(24),
            Field(Code, 8),
            Field(Outcome, 8),
            Field(Provider, 8),
            Skip(8),
            Skip(24),
            Skip(16),
            Field(Place, 16),
            Field(Gate, 8),
            Field(Device, 16),
            Field(Line, 16),
            Skip(8),
            Field(Mission, 16),
            Field(Vehicle, 16),
            Skip(8),
            Skip(5),
            Skip(240),
            Skip(16),
            Skip(8),
            Skip(16),
            Skip(16),
            Skip(16),
            Skip(16),
            Skip(16),
            Field(Contract, 5),
            Skip(16),
            Marked(&[Skip(14), Skip(11), Skip(1), Skip(2), Skip(2)]),
        ]),
    ])
};

impl Event {
    fn new(record: &Record) -> Self {
        let mut event = Self::default();
        let mut date = day(0);
        EVENT.walk(record, |field, value| match field {
            EventField::Day => date = day(value),
            EventField::Minute => event.at = Time::of_minutes(value as u16).map(|time| Moment { date, time }),
            EventField::Code => {
                event.transport = Some(Transport::of((value >> 4) as u8));
                event.action = Some(Action::of(value as u8 & 0x0F));
            }
            EventField::Outcome => event.result = Some(Outcome::of(value as u8)),
            EventField::Provider => event.provider = Some(value as u8),
            EventField::Place => {
                let (group, station) = ((value >> 9) as u8, (value >> 4) as u8 & 0x1F);
                event.place = Some(Place { group, station, part: value as u8 & 0x0F });
            }
            EventField::Gate => event.gate = Some(value as u8),
            EventField::Device => event.device = Some(value as u16),
            EventField::Line => event.line = Some(value as u16),
            EventField::Mission => event.mission = Some(value as u16),
            EventField::Vehicle => event.vehicle = Some(value as u16),
            EventField::Contract => event.contract = Some(value as u8),
        });
        event
    }

    fn is_on_bus(&self) -> bool {
        matches!(self.transport, Some(Transport::UrbanBus | Transport::InterurbanBus))
    }

    pub fn line(&self) -> Option<Line> {
        let number = self.line?;
        Some(match (self.transport, number) {
            (Some(Transport::Metro), 103) => Line::ThreeBis,
            (Some(Transport::CommuterTrain), 16..=41) => Line::Rer((b'A' + (number - 16) as u8).into()),
            (Some(Transport::Tram), 1 | 13) => Line::Tram("T3a"),
            (Some(Transport::Tram), 9) => Line::Tram("T9"),
            (Some(Transport::Tram), 16) => Line::Tram("T6"),
            (Some(Transport::Tram), 18) => Line::Tram("T8"),
            _ => Line::Number(number),
        })
    }

    /// The door of a bus.
    pub fn door(&self) -> Option<Door> {
        let [code, _] = self.device.filter(|_| self.is_on_bus())?.to_be_bytes();
        Some(Door { number: code / 2 + 1, is_left: code % 2 != 0 })
    }

    /// The machine that read the card, when it was none on a bus.
    pub fn device(&self) -> Option<u16> {
        let device = self.device.filter(|_| !self.is_on_bus())?;
        let is_train_of_sncf = self.transport == Some(Transport::CommuterTrain) && self.provider == Some(SNCF);
        Some(if is_train_of_sncf { device & 0xFF } else { device })
    }

    /// The part of the network, for a train or a tram.
    pub fn sector(&self) -> Option<&'static str> {
        let is_known = matches!(self.transport, Some(Transport::CommuterTrain | Transport::Tram));
        SECTORS.get(usize::from(self.place.filter(|_| is_known)?.group / 10)).copied()
    }
}
