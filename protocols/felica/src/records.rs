// SPDX-License-Identifier: GPL-3.0-only

//! How the memory of a Standard is written: one thing after the other, each with a byte before it that says what it is.
//! So a card with many services and few blocks takes no more than one with few services and many blocks.

/// What each record starts with, and how long it is with that.
const SYSTEM: u8 = 0;
const LISTED_SYSTEM: u8 = 1;
const AREA: u8 = 2;
const SERVICE: u8 = 3;
const READ_SERVICE: u8 = 4;
const BLOCK: u8 = 5;
const LENGTHS: [usize; 6] = [1, 1, 7, 3, 3, 20];

pub(crate) const LONGEST: usize = LENGTHS[BLOCK as usize];
pub(crate) const LENGTH_OF_SERVICE: usize = LENGTHS[SERVICE as usize];

/// A part of a system, with the services from the first to the last one in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub code: u16,
    /// As a file counts them, from 0 on. The last one is 0 too when there is none.
    pub first: u16,
    pub last: u16,
}

/// A way to some blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Service {
    pub code: u16,
    /// Whether all of its blocks were read. It never is when that needs a key.
    pub is_read: bool,
}

/// What a service lets a reader do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    /// Any of its blocks can be asked for or written.
    Random { is_read_only: bool },
    /// A new block takes the place of the oldest one, as in the list of the last journeys.
    Cyclic { is_read_only: bool },
    /// It has money, or something else that is counted.
    Purse(Purse),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purse {
    Direct,
    Cashback,
    Decrement,
    ReadOnly,
}

/// A block that a card gave without a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StoredBlock<'a> {
    pub service: u16,
    pub number: u8,
    pub data: &'a [u8; 16],
}

/// An area or a service, in the order in which a card names them: each area before what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Node {
    Area(Area),
    Service(Service),
}

/// One of the systems of a Standard, and what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct System<'a> {
    /// Its place on the card, which is also what a reader calls it by.
    pub index: u8,
    pub code: u16,
    records: &'a [u8],
    /// Where the records start in the memory.
    start: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Record<'a> {
    System { is_listed: bool },
    Area(Area),
    Service(Service),
    Block(StoredBlock<'a>),
}

/// What a file has in a list of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Area,
    Service,
    Block,
}

impl Service {
    /// Whether its blocks can be read without a key.
    pub fn is_public(&self) -> bool {
        self.code & 0x01 != 0
    }

    pub fn sort(&self) -> Sort {
        let is_read_only = self.code & 0x02 != 0;
        match (self.code & 0x10 != 0, self.code & 0x04 != 0) {
            (false, false) => Sort::Random { is_read_only },
            (false, true) => Sort::Cyclic { is_read_only },
            (true, false) => Sort::Purse(if is_read_only { Purse::Cashback } else { Purse::Direct }),
            (true, true) => Sort::Purse(if is_read_only { Purse::ReadOnly } else { Purse::Decrement }),
        }
    }
}

impl Record<'_> {
    fn kind(&self) -> Option<Kind> {
        match self {
            Self::System { .. } => None,
            Self::Area(_) => Some(Kind::Area),
            Self::Service(_) => Some(Kind::Service),
            Self::Block(_) => Some(Kind::Block),
        }
    }

    pub fn write(&self, room: &mut [u8; LONGEST]) -> usize {
        let kind = match *self {
            Self::System { is_listed: false } => SYSTEM,
            Self::System { is_listed: true } => LISTED_SYSTEM,
            Self::Area(Area { code, first, last }) => {
                for (place, number) in room[1..].as_chunks_mut().0.iter_mut().zip([code, first, last]) {
                    *place = number.to_le_bytes();
                }
                AREA
            }
            Self::Service(Service { code, is_read }) => {
                [room[1], room[2]] = code.to_le_bytes();
                if is_read { READ_SERVICE } else { SERVICE }
            }
            Self::Block(StoredBlock { service, number, data }) => {
                [room[1], room[2]] = service.to_le_bytes();
                room[3] = number;
                room[4..].copy_from_slice(data);
                BLOCK
            }
        };
        room[0] = kind;
        LENGTHS[usize::from(kind)]
    }
}

/// The record at the start of the memory, and how long it is.
pub(crate) fn first(memory: &[u8]) -> Option<(Record<'_>, usize)> {
    let kind = *memory.first()?;
    let length = *LENGTHS.get(usize::from(kind))?;
    let number = |at: usize| Some(u16::from_le_bytes([*memory.get(at)?, *memory.get(at + 1)?]));
    let record = match kind {
        SYSTEM | LISTED_SYSTEM => Record::System { is_listed: kind == LISTED_SYSTEM },
        AREA => Record::Area(Area { code: number(1)?, first: number(3)?, last: number(5)? }),
        SERVICE | READ_SERVICE => Record::Service(Service { code: number(1)?, is_read: kind == READ_SERVICE }),
        _ => Record::Block(StoredBlock {
            service: number(1)?,
            number: *memory.get(3)?,
            data: memory.get(4..length)?.try_into().ok()?,
        }),
    };
    Some((record, length))
}

/// All records from here on, each with its place.
pub(crate) fn all(memory: &[u8], start: usize) -> impl Iterator<Item = (usize, Record<'_>)> + Clone {
    let mut rest = memory;
    let mut at = start;
    core::iter::from_fn(move || {
        let (record, length) = first(rest)?;
        rest = rest.get(length..)?;
        at += length;
        Some((at - length, record))
    })
}

impl<'a> System<'a> {
    /// Finds one by its place, in the records of all of them.
    pub(crate) fn find(memory: &'a [u8], codes: &[u16], index: usize) -> Option<Self> {
        let code = *codes.get(index)?;
        let mut systems =
            all(memory, 0).filter(|(_, record)| matches!(record, Record::System { .. })).map(|(at, _)| at).skip(index);
        // One that nobody asked yet has no records.
        let start = systems.next().unwrap_or(memory.len());
        let end = systems.next().unwrap_or(memory.len());
        Some(Self { index: index as u8, code, records: &memory[start..end], start })
    }

    pub(crate) fn records(&self) -> impl Iterator<Item = (usize, Record<'a>)> + Clone + use<'a> {
        all(self.records, self.start)
    }

    /// Whether all of its areas and services are known.
    pub fn is_listed(&self) -> bool {
        matches!(self.records().next(), Some((_, Record::System { is_listed: true })))
    }

    /// Whether everything is known that a reader without keys can know.
    pub fn is_whole(&self) -> bool {
        self.is_listed() && self.unread().next().is_none()
    }

    /// Where the records of one sort are in the memory.
    pub(crate) fn places(&self, sort: Kind) -> impl Iterator<Item = usize> + use<'a> {
        self.records().filter(move |(_, record)| record.kind() == Some(sort)).map(|(at, _)| at)
    }

    /// The first service with this code that was read.
    pub(crate) fn place_of_read(&self, service: u16) -> Option<usize> {
        self.records().find_map(|(at, record)| match record {
            Record::Service(Service { code, is_read: true }) if code == service => Some(at),
            _ => None,
        })
    }

    pub fn areas(&self) -> impl Iterator<Item = Area> + Clone + use<'a> {
        self.records().filter_map(|(_, record)| if let Record::Area(area) = record { Some(area) } else { None })
    }

    pub fn services(&self) -> impl Iterator<Item = Service> + Clone + use<'a> {
        self.records()
            .filter_map(|(_, record)| if let Record::Service(service) = record { Some(service) } else { None })
    }

    /// The blocks that were read, of all services.
    pub fn blocks(&self) -> impl Iterator<Item = StoredBlock<'a>> + Clone + use<'a> {
        self.records().filter_map(|(_, record)| if let Record::Block(block) = record { Some(block) } else { None })
    }

    /// The services that need no key and were not read to their end.
    pub fn unread(&self) -> impl Iterator<Item = Service> + Clone + use<'a> {
        self.services().filter(|service| service.is_public() && !service.is_read)
    }

    /// Its areas and services, each area before what is in it.
    pub fn nodes(&self) -> impl Iterator<Item = Node> + Clone + use<'a> {
        let mut areas = self.areas().peekable();
        let mut services = self.services().peekable();
        let mut at = 0;
        core::iter::from_fn(move || {
            if services.peek().is_none() {
                return areas.next().map(Node::Area);
            }
            if let Some(area) = areas.next_if(|area| area.first <= at) {
                return Some(Node::Area(area));
            }
            at += 1;
            services.next().map(Node::Service)
        })
    }
}
