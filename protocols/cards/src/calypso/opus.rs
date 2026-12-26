// SPDX-License-Identifier: GPL-3.0-only

//! Opus, of Montréal, Québec and the towns around them.

use super::tree::Node;
use super::{File, Memory, Record, birthday, day};
use crate::bits::named;
use crate::{Date, Moment, Time};

#[derive(Clone, Copy, Debug)]
pub struct Opus<'a> {
    pub(super) memory: &'a Memory,
}

/// About the card and who has it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Environment {
    pub version: u8,
    pub issuer: Option<u8>,
    pub ends: Option<Date>,
    /// One bit, and nobody says what it means.
    pub status: Option<bool>,
    pub is_used: Option<bool>,
    pub birthday: Option<Date>,
}

/// A ticket or a pass.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Contract {
    /// [`provider`] has the name.
    pub provider: Option<u8>,
    pub tariff: Option<Tariff>,
    pub starts: Option<Date>,
    pub ends: Option<Date>,
    pub seller: Option<u8>,
    pub sold: Option<Moment>,
    /// It is not good any more.
    pub is_inhibited: bool,
    pub is_used: bool,
}

/// A time that the card was held up to something.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Event {
    pub result: Option<u8>,
    pub provider: Option<u8>,
    pub transport: Option<Transport>,
    /// [`line`] has its name.
    pub line: Option<u16>,
    pub direction: Option<u8>,
    /// The number of the contract that it was, which starts at 1.
    pub contract: Option<u8>,
    pub is_simulation: bool,
    pub at: Option<Moment>,
    /// When the trip began.
    pub first: Option<Moment>,
}

codes! {
    Transport: u16 {
        Bus = 0x65,
        Metro = 0xC9,
    }
}

codes! {
    Tariff: u16 {
        Month = 0xB1,
        Week = 0xB2,
        SecondWeek = 0xC9,
        Trips = 0x1C7,
        StudentMonth = 0xA34,
        ThirdWeek = 0xA3E,
    }
}

const PROVIDERS: &[(u8, &str)] = &[
    (0x01, "STM"),
    (0x02, "STM"),
    (0x03, "RTL"),
    (0x04, "RTM"),
    (0x05, "RTC"),
    (0x06, "STL"),
    (0x10, "STLévis"),
    (0x20, "Chrono"),
];

/// The four lines of the metro, and those lines of the bus of which somebody knows the number.
#[rustfmt::skip]
const LINES: &[(u16, &str)] = &[
    (1, "Green"), (2, "Orange"), (3, "Yellow"), (4, "Blue"),
    (13, "18"), (15, "24"), (16, "25"), (17, "27"), (18, "28"), (22, "32"), (23, "33"), (24, "34"), (26, "37"),
    (29, "43"), (30, "44"), (31, "45"), (33, "47"), (34, "48"), (35, "49"), (36, "51"), (40, "55"), (44, "61"),
    (46, "64"), (48, "67"), (49, "68"), (50, "69"), (51, "70"), (59, "80"), (60, "85"), (61, "86"), (63, "90"),
    (65, "93"), (68, "97"), (73, "103"), (74, "104"), (75, "105"), (77, "107"), (79, "109"), (80, "110"),
    (81, "112"), (82, "113"), (87, "121"), (89, "124"), (90, "125"), (92, "128"), (93, "129"), (94, "131"),
    (97, "138"), (98, "139"), (99, "140"), (100, "141"), (103, "146"), (108, "161"), (109, "162"), (110, "164"),
    (111, "165"), (113, "168"), (116, "171"), (120, "177"), (121, "179"), (126, "185"), (128, "187"), (130, "189"),
    (132, "191"), (134, "192/193"), (136, "195"), (138, "197"), (141, "201"), (145, "205"), (147, "207"),
    (148, "208"), (149, "209"), (151, "211"), (155, "216"), (156, "217"), (165, "410"), (169, "470"), (211, "467"),
    (218, "427"), (219, "747"), (226, "41"), (231, "26"), (234, "136"), (237, "401"), (242, "419"), (253, "487"),
    (255, "495"), (256, "496"), (257, "715"), (261, "405"),
];

/// Who runs a line.
pub fn provider(code: u8) -> Option<&'static str> {
    named(PROVIDERS, code)
}

/// What is written on a train or a bus.
pub fn line(code: u16) -> Option<&'static str> {
    named(LINES, code)
}

impl Opus<'_> {
    pub fn environment(&self) -> Option<Environment> {
        self.memory.first(File::Environment).map(Environment::new)
    }

    /// With their numbers, by which an [`Event`] names them.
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
    Ends,
    Status,
    IsUsed,
    Birthday,
}

const PROFILE: Node<EnvironmentField> = Node::Marked(&[Node::Skip(6), Node::Skip(14), Node::Skip(0)]);
const ENVIRONMENT: Node<EnvironmentField> = {
    use EnvironmentField::*;
    use Node::*;
    All(&[
        Field(Version, 6),
        Marked(&[
            Skip(24),
            Field(Issuer, 8),
            Field(Ends, 14),
            Marked(&[Field(Status, 1), Skip(0), Field(IsUsed, 1), Skip(0)]),
            Skip(0),
            Skip(0),
            Skip(0),
        ]),
        Marked(&[
            Marked(&[Field(Birthday, 32), Skip(0)]),
            Times(4, &PROFILE),
            Skip(6),
            Skip(0),
            Skip(0),
            Skip(0),
            Skip(0),
            Skip(0),
        ]),
    ])
};

impl Environment {
    fn new(record: &Record) -> Self {
        let mut environment = Self::default();
        ENVIRONMENT.walk(record, |field, value| match field {
            EnvironmentField::Version => environment.version = value as u8,
            EnvironmentField::Issuer => environment.issuer = Some(value as u8),
            EnvironmentField::Ends => environment.ends = Some(day(value)),
            EnvironmentField::Status => environment.status = Some(value != 0),
            EnvironmentField::IsUsed => environment.is_used = Some(value != 0),
            EnvironmentField::Birthday => environment.birthday = birthday(value),
        });
        environment
    }
}

#[derive(Clone, Copy)]
enum ContractField {
    Provider,
    Tariff,
    Starts,
    Ends,
    Seller,
    SaleDay,
    SaleMinute,
    IsInhibited,
    IsUsed,
}

const CONTRACT: Node<ContractField> = {
    use ContractField::*;
    use Node::*;
    Marked(&[
        Field(Provider, 8),
        Field(Tariff, 16),
        Marked(&[Field(Starts, 14), Field(Ends, 14)]),
        Marked(&[
            Field(Seller, 8),
            Skip(32),
            Field(SaleDay, 14),
            Field(SaleMinute, 11),
            Skip(14),
            Skip(14),
            Skip(14),
            Field(IsInhibited, 1),
            Field(IsUsed, 1),
        ]),
        Skip(0),
        Skip(0),
        Skip(0),
    ])
};

impl Contract {
    fn new(record: &Record) -> Self {
        let mut contract = Self::default();
        let mut sale = None;
        CONTRACT.walk(record, |field, value| match field {
            ContractField::Provider => contract.provider = Some(value as u8),
            ContractField::Tariff => contract.tariff = Some(Tariff::of(value as u16)),
            ContractField::Starts => contract.starts = Some(day(value)),
            ContractField::Ends => contract.ends = Some(day(value)),
            ContractField::Seller => contract.seller = Some(value as u8),
            ContractField::SaleDay => sale = Some(day(value)),
            ContractField::SaleMinute => contract.sold = moment(sale, value),
            ContractField::IsInhibited => contract.is_inhibited = value != 0,
            ContractField::IsUsed => contract.is_used = value != 0,
        });
        contract
    }
}

#[derive(Clone, Copy)]
enum EventField {
    Day,
    Minute,
    Outcome,
    Provider,
    Place,
    Line,
    Contract,
    FirstDay,
    FirstMinute,
    IsSimulation,
    Direction,
}

const EVENT: Node<EventField> = {
    use EventField::*;
    use Node::*;
    All(&[
        Field(Day, 14),
        Field(Minute, 11),
        Skip(19),
        Marked(&[
            Skip(8),
            Field(Outcome, 8),
            Field(Provider, 8),
            Field(Place, 16),
            Field(Line, 16),
            Skip(16),
            Skip(16),
            Field(Contract, 5),
            Marked(&[
                Field(FirstDay, 14),
                Field(FirstMinute, 11),
                Field(IsSimulation, 1),
                Field(Direction, 4),
                Skip(4),
                Skip(4),
                Skip(4),
            ]),
        ]),
    ])
};

impl Event {
    fn new(record: &Record) -> Self {
        let mut event = Self::default();
        let mut date = None;
        EVENT.walk(record, |field, value| match field {
            EventField::Day | EventField::FirstDay => date = Some(day(value)),
            EventField::Minute => event.at = moment(date.take(), value),
            EventField::FirstMinute => event.first = moment(date.take(), value),
            EventField::Outcome => event.result = Some(value as u8),
            EventField::Provider => event.provider = Some(value as u8),
            EventField::Place => event.transport = Some(Transport::of(value as u16)),
            EventField::Line => event.line = Some(value as u16),
            EventField::Contract => event.contract = Some(value as u8),
            EventField::IsSimulation => event.is_simulation = value != 0,
            EventField::Direction => event.direction = Some(value as u8),
        });
        event
    }
}

fn moment(date: Option<Date>, minutes: u32) -> Option<Moment> {
    Some(Moment { date: date?, time: Time::of_minutes(minutes as u16)? })
}
