// SPDX-License-Identifier: GPL-3.0-only

//! The part of a card file that a FeliCa has. The file has it as Momentum writes it, in all but one thing: a card that was
//! not read to its end has lines more, which say what is missing. Momentum skips lines that it does not know.

use core::fmt::{self, Write};

use oxiflipper_files::{Data, Error, Fault, Items, Line, Part, Value};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{Head, Load, NO_ROOM, Stored};

use crate::card::MOST_SYSTEMS;
use crate::records::{self, Area, Record, Service, StoredBlock, System};
use crate::{Card, Family, Identity, Kind, LiteBlock};

const VERSION: &str = "Data format version";
const IDM: &str = "Manufacture id";
const PMM: &str = "Manufacture parameter";
const IC: &str = "IC Type";
const BLOCKS: &str = "Blocks total";
const READ: &str = "Blocks read";
const SYSTEMS: &str = "System found";
const AREAS: &str = "Area found";
const SERVICES: &str = "Service found";
const TREE: &str = "Directory Tree";
const PUBLIC_BLOCKS: &str = "Public blocks read";
const BLOCK: &str = "Block ";
const SYSTEM: &str = "System ";
const AREA: &str = "Area ";
const SERVICE: &str = "Service ";
/// Only in our files. The first one has the numbers of blocks of a Lite whose zeros are none.
const MISSING: &str = "Blocks not read";
/// The services whose blocks are not all there.
const UNREAD: &str = "Services not read";
/// Whether there can be more areas and services than these.
const IS_CUT: &str = "List not complete";
/// The same for the systems.
const HAS_MORE_SYSTEMS: &str = "Systems not complete";

const NOW: u32 = 2;
/// Every card was a Lite in this one.
const ONLY_LITE: u32 = 1;

/// How many areas can be inside of each other.
const DEEPEST: usize = 8;

/// The first words of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Named(&'static str),
    Block(u8),
    System(u8),
    Area(u16),
    Service(u16),
    PublicBlock(u16),
}

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self::Named(name)
    }
}

impl oxiflipper_files::Key for Key {}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(name) => f.write_str(name),
            Self::Block(at) => write!(f, "{BLOCK}{at}"),
            Self::System(at) => write!(f, "{SYSTEM}{at:02X}"),
            Self::Area(at) => write!(f, "{AREA}{at:03X}"),
            Self::Service(at) => write!(f, "{SERVICE}{at:03X}"),
            Self::PublicBlock(at) => write!(f, "{BLOCK}{at:04X}"),
        }
    }
}

/// A card on its way into a file.
#[derive(Clone, Copy, Debug)]
pub struct Saving<'a> {
    card: &'a Card,
    ic: IcName<'a>,
    missing: Missing<'a>,
    codes: Codes<'a>,
    records: Records<'a>,
    tree: Tree<'a>,
    unread: Unread<'a>,
}

#[derive(Clone, Copy, Debug)]
struct IcName<'a>(&'a Card);

impl Items for IcName<'_> {
    fn count(&self) -> usize {
        1
    }

    fn write(&self, _: usize, out: &mut dyn Write) -> fmt::Result {
        let [rom, code, ..] = self.0.identity.pmm;
        let Some(ic) = self.0.identity.ic() else {
            // Momentum has no words for this one.
            return match code {
                0xFF => Ok(()),
                _ => write!(
                    out,
                    "Unknown IC {code:02X} ROM {rom:02X}: Please submit an issue on GitHub and help us identify."
                ),
            };
        };
        let (family, after) = match ic.family {
            Family::Standard => ("Standard ", ""),
            Family::Mobile if ic.model.is_some() => ("Mobile IC, Chip ", ""),
            Family::Mobile => ("Mobile IC", ""),
            Family::Plug => ("Plug ", ", NFC Dynamic Tag"),
            Family::LinkAsPlug => ("Link ", ", Plug Mode"),
            Family::LinkAsLite => ("Link ", ", Lite-S Mode or Lite-S HT Mode"),
            Family::LinkAsPeer => ("Link ", ", NFC-DEP Mode"),
            Family::Lite => ("Lite ", ""),
            Family::LiteS => ("Lite-S ", ""),
        };
        let transit = if ic.is_for_transit { ", Japan Transit IC" } else { "" };
        write!(out, "FeliCa {family}{}{after}{transit}", ic.model.unwrap_or_default())
    }
}

/// The blocks of a Lite that nobody knows.
#[derive(Clone, Copy, Debug)]
struct Missing<'a>(&'a Card);

impl Items for Missing<'_> {
    fn count(&self) -> usize {
        self.0.missing().count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        self.0.missing().nth(at).map_or(Ok(()), |block| write!(out, "{}", block.position()))
    }
}

/// The codes of the systems.
#[derive(Clone, Copy, Debug)]
struct Codes<'a>(&'a Card);

impl Items for Codes<'_> {
    fn count(&self) -> usize {
        self.0.systems().count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        self.0.system(at).map_or(Ok(()), |system| write!(out, "{:04X}", system.code))
    }
}

/// The areas, services and blocks of a Standard, by their place in the memory.
#[derive(Clone, Copy, Debug)]
struct Records<'a>(&'a Card);

impl Items for Records<'_> {
    fn count(&self) -> usize {
        self.0.systems().flat_map(|system| system.records()).count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        match self.0.record(at) {
            Some(Record::Area(Area { code, first, last })) => {
                write!(out, "| Code {code:04X} | Services #{first:03X}-#{last:03X} |")
            }
            Some(Record::Service(service)) => {
                let code = service.code;
                let who = if service.is_public() { "Public " } else { "Private" };
                write!(out, "| Code {code:04X} | Attrib. {:02X} | {who} |{}|", code & 0x3F, sort(code))
            }
            Some(Record::Block(block)) => {
                write!(out, "| Service code {:04X} | Block index {:02X} | Data: ", block.service, block.number)?;
                block.data.iter().try_for_each(|byte| write!(out, "{byte:02X} "))?;
                out.write_str("|")
            }
            Some(Record::System { .. }) | None => Ok(()),
        }
    }
}

/// What a service lets a reader do, in the words of Momentum. It takes a service whose new blocks replace the oldest ones
/// for one whose blocks can be written in any order, which [`Service::sort`] does not.
fn sort(code: u16) -> &'static str {
    let is_read_only = code & 0x02 != 0;
    match (code & 0x10 != 0, code >> 1 & 3) {
        (true, 0) => " Purse  | Direct     ",
        (true, 1) => " Purse  | Cashback   ",
        (true, 2) => " Purse  | Decrement  ",
        (true, _) => " Purse  | Read Only  ",
        _ if code & 0x08 != 0 && is_read_only => " Random | Read Only  ",
        _ if code & 0x08 != 0 => " Random | Read/Write ",
        _ if is_read_only => " Cyclic | Read Only  ",
        _ => " Cyclic | Read/Write ",
    }
}

/// The areas and services of each system as a drawing, which is only there to be looked at.
#[derive(Clone, Copy, Debug)]
struct Tree<'a>(&'a Card);

impl Items for Tree<'_> {
    fn count(&self) -> usize {
        self.0.systems().count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        out.write_str("\n+++ ... are public services\n||| ... are private services\n")?;
        let Some(system) = self.0.system(at) else { return Ok(()) };
        let mut areas = system.areas().peekable();
        let mut last = [0; DEEPEST];
        let mut depth = 0;
        for (at, service) in (0..).zip(system.services()) {
            while let Some(area) = areas.next_if(|area| area.first == at) {
                indent(out, depth, "|")?;
                writeln!(out, "- AREA_{:04X}/", area.code >> 6)?;
                if let Some(place) = last.get_mut(depth) {
                    *place = area.last;
                    depth += 1;
                }
            }
            indent(out, depth, if service.is_public() { "+" } else { "|" })?;
            // One that is in no area has its line too.
            let start = match (depth, service.is_public()) {
                (0, true) => "+",
                (0, false) => "|",
                _ => "",
            };
            writeln!(out, "{start}- serv_{:04X}", service.code)?;
            if depth > 0 && at >= last[depth - 1] {
                depth -= 1;
            }
        }
        Ok(())
    }
}

fn indent(out: &mut dyn Write, depth: usize, line: &str) -> fmt::Result {
    (1..depth).try_for_each(|_| write!(out, "{line} "))?;
    if depth > 0 { out.write_str(line) } else { Ok(()) }
}

/// The services of each system whose blocks are not all there.
#[derive(Clone, Copy, Debug)]
struct Unread<'a>(&'a Card);

impl Items for Unread<'_> {
    fn count(&self) -> usize {
        self.0.systems().count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        let services = self.0.system(at).into_iter().flat_map(|system| system.unread());
        services.enumerate().try_for_each(|(at, service)| {
            out.write_str(if at == 0 { "" } else { " " })?;
            write!(out, "{:04X}", service.code)
        })
    }
}

impl<'a> Saving<'a> {
    pub const fn new(card: &'a Card) -> Self {
        Self {
            card,
            ic: IcName(card),
            missing: Missing(card),
            codes: Codes(card),
            records: Records(card),
            tree: Tree(card),
            unread: Unread(card),
        }
    }

    /// A line of a Lite by its number.
    fn lite(&self, at: usize) -> Option<Line<'_, Key>> {
        let card = self.card;
        let blocks = usize::from(card.blocks);
        Some(match at {
            0 => Line::Comment("Felica Lite specific data"),
            1 => Line::Field(Key::Named(BLOCKS), Data::Number(card.blocks.into())),
            2 => Line::Field(Key::Named(READ), Data::Number(card.read.into())),
            _ if at - 3 < blocks => Line::Field(Key::Block(at as u8 - 3), Data::Bytes(card.cell(at - 3))),
            _ if at - 3 == blocks && card.missing().next().is_some() => {
                Line::Field(Key::Named(MISSING), Data::Items(&self.missing))
            }
            _ => return None,
        })
    }

    fn standard(&self, at: usize) -> Option<Line<'_, Key>> {
        match at {
            0 => Some(Line::Comment("Felica Standard specific data")),
            1 => Some(count(SYSTEMS, self.card.systems().count())),
            _ => {
                let mut at = at - 2;
                let line = self.card.systems().find_map(|system| self.system(system, &mut at));
                let cut = self.card.is_cut().then_some(Line::Comment(NO_ROOM));
                let more = Line::Field(Key::Named(HAS_MORE_SYSTEMS), Data::Switch(true));
                let more = self.card.has_more_systems.then_some(more);
                line.or_else(|| cut.into_iter().chain(more).nth(at))
            }
        }
    }

    /// A line of a system by its number, or None with the number that is left for the next systems.
    fn system(&self, system: System<'a>, at: &mut usize) -> Option<Line<'_, Key>> {
        let index = usize::from(system.index);
        let [areas, services, blocks] =
            [records::Kind::Area, records::Kind::Service, records::Kind::Block].map(|sort| system.places(sort).count());
        let is_cut = !system.is_listed();
        let has_unread = system.unread().next().is_some();
        let lengths = [5, areas, 2, services, 3, blocks, is_cut.into(), has_unread.into()];
        let part = lengths.iter().position(|length| {
            let is_here = *at < *length;
            *at -= if is_here { 0 } else { *length };
            is_here
        })?;
        let record = |key: fn(u16) -> Key, sort| {
            let place = system.places(sort).nth(*at).unwrap_or_default();
            Line::Field(key(*at as u16), Data::Item(&self.records, place))
        };
        Some(match (part, *at) {
            (0, 2) => Line::Field(Key::System(system.index), Data::Item(&self.codes, index)),
            (0, 4) => count(AREAS, areas),
            (1, _) => record(Key::Area, records::Kind::Area),
            (2, 1) => count(SERVICES, services),
            (3, _) => record(Key::Service, records::Kind::Service),
            (4, 1) => Line::Field(Key::Named(TREE), Data::Item(&self.tree, index)),
            (4, 2) => count(PUBLIC_BLOCKS, blocks),
            (5, _) => record(Key::PublicBlock, records::Kind::Block),
            (6, _) => Line::Field(Key::Named(IS_CUT), Data::Switch(true)),
            (7, _) => Line::Field(Key::Named(UNREAD), Data::Item(&self.unread, index)),
            _ => Line::Empty,
        })
    }

    fn line(&self, at: usize) -> Option<Line<'_, Key>> {
        Some(match at {
            0 => Line::Comment("FeliCa specific data"),
            1 => count(VERSION, NOW as usize),
            2 => Line::Field(Key::Named(IDM), Data::Bytes(&self.card.identity.idm)),
            3 => Line::Field(Key::Named(PMM), Data::Bytes(&self.card.identity.pmm)),
            4 => Line::Field(Key::Named(IC), Data::Item(&self.ic, 0)),
            5 => Line::Empty,
            _ => {
                return match self.card.kind() {
                    Kind::Lite => self.lite(at - 6),
                    Kind::Standard => self.standard(at - 6),
                    Kind::Other => None,
                };
            }
        })
    }
}

fn count(key: &'static str, count: usize) -> Line<'static, Key> {
    Line::Field(Key::Named(key), Data::Number(count as u32))
}

impl Stored for Saving<'_> {
    type Key = Key;

    fn protocol(&self) -> Protocol {
        Protocol::Felica
    }

    fn uid(&self) -> &[u8] {
        &self.card.identity.idm
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Key>> {
        (0..).map_while(|at| self.line(at))
    }
}

/// Reads the part of a file that a FeliCa has, into a card.
///
/// When the card has no room for all of a Standard, it has the first things, and says that it is not whole.
#[derive(Debug)]
pub struct Loading<'a> {
    card: &'a mut Card,
    version: Option<u32>,
    idm: Option<[u8; 8]>,
    pmm: Option<[u8; 8]>,
    has_blocks: bool,
    has_read: bool,
    systems: Option<u32>,
    /// The system whose lines come now.
    now: Option<Now>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Now {
    /// Where its records start.
    start: usize,
    /// How many areas, services and blocks there were, and how many there have to be.
    areas: Counted,
    services: Counted,
    blocks: Counted,
    is_cut: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Counted {
    there: u32,
    all: Option<u32>,
}

impl Counted {
    /// Whether this line is the next one, and not one that was there before.
    fn is_next(&mut self, number: Option<u16>) -> bool {
        let is_next = number.map(u32::from) == Some(self.there) && self.all.is_some_and(|all| self.there < all);
        self.there += u32::from(is_next);
        is_next
    }

    fn is_whole(&self) -> bool {
        self.all == Some(self.there)
    }

    fn take(&mut self, value: Value<'_>) -> Result<(), Error> {
        let all = number(value)?;
        self.all = self.all.or(Some(all));
        Ok(())
    }
}

impl<'a> Loading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self { card, version: None, idm: None, pmm: None, has_blocks: false, has_read: false, systems: None, now: None }
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    /// Who it is, and with that which lines come next.
    fn identify(&mut self) {
        let (Some(version), Some(idm), Some(pmm)) = (self.version, self.idm, self.pmm) else { return };
        let identity = Identity { idm, pmm };
        self.card.clear(identity, if version == ONLY_LITE { Kind::Lite } else { identity.kind() });
        self.card.blocks = 0;
    }

    fn is_identified(&self) -> bool {
        self.version.is_some() && self.idm.is_some() && self.pmm.is_some()
    }

    fn read_lite(&mut self, key: &str, value: Value<'_>) -> Result<bool, Error> {
        match key {
            BLOCKS if !self.has_blocks => {
                self.card.blocks = count_of_blocks(value)?;
                self.has_blocks = true;
            }
            READ if !self.has_read => {
                self.card.read = count_of_blocks(value)?;
                self.has_read = true;
            }
            MISSING => {
                for at in value.numbers::<u8>() {
                    let block = LiteBlock::at(at?.into()).ok_or(value.error(Fault::OutOfRange))?;
                    self.card.forget(block);
                }
            }
            BLOCKS | READ => {}
            _ => {
                let number = key.strip_prefix(BLOCK).and_then(|number| number.parse::<u8>().ok());
                let Some(block) = number.and_then(|at| LiteBlock::at(at.into())) else { return Ok(false) };
                if self.card.block(block).is_none() {
                    let bytes = value.bytes().all::<18>()?;
                    let (status, data) = bytes.split_at(2);
                    if let (Ok(status), Ok(data)) = (status.try_into(), data.try_into()) {
                        self.card.write(block, status, data);
                    }
                }
            }
        }
        Ok(true)
    }

    /// The lines of a system are over.
    fn close(&mut self) {
        if let Some(now) = self.now.take()
            && (now.is_cut || ![now.areas, now.services, now.blocks].iter().all(Counted::is_whole))
        {
            self.card.change(now.start, Record::System { is_listed: false });
        }
    }

    fn read_standard(&mut self, key: &str, value: Value<'_>) -> Result<bool, Error> {
        let wrong = value.error(Fault::Unknown);
        if key == SYSTEMS {
            let count = number(value)?;
            if count as usize > MOST_SYSTEMS {
                return Err(value.error(Fault::OutOfRange));
            }
            self.systems = self.systems.or(Some(count));
            return Ok(true);
        }
        if key == HAS_MORE_SYSTEMS {
            self.card.has_more_systems |= value.switches().one()?;
            return Ok(true);
        }
        let hex = |prefix: &str| u16::from_str_radix(key.strip_prefix(prefix)?, 16).ok();
        if let Some(index) = hex(SYSTEM) {
            let there = self.card.systems().count();
            if usize::from(index) == there && self.systems.is_some_and(|count| there < count as usize) {
                let code = u16::from_str_radix(value.text()?, 16).map_err(|_| wrong)?;
                self.close();
                self.card.add_system(code);
                let start = self.card.add(Record::System { is_listed: true });
                self.now = start.map(|start| Now { start, ..Now::default() });
            }
            return Ok(true);
        }
        // Without a system there is no room for one, and none for what is in it.
        let Some(now) = &mut self.now else { return Ok(false) };
        match key {
            AREAS => now.areas.take(value)?,
            SERVICES => now.services.take(value)?,
            PUBLIC_BLOCKS => now.blocks.take(value)?,
            IS_CUT => now.is_cut |= value.switches().one()?,
            UNREAD => {
                for code in value.words() {
                    let code = u16::from_str_radix(code?, 16).map_err(|_| wrong)?;
                    self.leave_unread(code);
                }
            }
            _ if key.starts_with(AREA) => {
                if now.areas.is_next(hex(AREA)) {
                    let text = value.text()?;
                    let numbers = (after(text, "Code "), after(text, "Services #"), after(text, "-#"));
                    let (Some(code), Some(first), Some(last)) = numbers else { return Err(wrong) };
                    now.is_cut |= self.card.add(Record::Area(Area { code, first, last })).is_none();
                }
            }
            _ if key.starts_with(SERVICE) => {
                if now.services.is_next(hex(SERVICE)) {
                    let code = after(value.text()?, "Code ").ok_or(wrong)?;
                    let service = Service { code, is_read: false };
                    let service = Service { is_read: service.is_public(), ..service };
                    now.is_cut |= self.card.add(Record::Service(service)).is_none();
                }
            }
            _ if key.starts_with(BLOCK) => {
                if now.blocks.is_next(hex(BLOCK)) {
                    let text = value.text()?;
                    let (Some(service), Some(number), Some(data)) =
                        (after(text, "Service code "), after(text, "Block index "), data(text))
                    else {
                        return Err(wrong);
                    };
                    let number = u8::try_from(number).map_err(|_| wrong)?;
                    if self.card.add(Record::Block(StoredBlock { service, number, data: &data })).is_none() {
                        self.leave_unread(service);
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Not all blocks of a service of this system are there.
    fn leave_unread(&mut self, code: u16) {
        let last = self.card.systems().last();
        let place = last.and_then(|system| system.place_of_read(code));
        if let Some(at) = place {
            self.card.change(at, Record::Service(Service { code, is_read: false }));
        }
    }
}

fn number(value: Value<'_>) -> Result<u32, Error> {
    value.numbers().one()
}

fn eight_bytes(value: Value<'_>) -> Result<[u8; 8], Error> {
    value.bytes().all()
}

/// How many blocks of a Lite there are.
fn count_of_blocks(value: Value<'_>) -> Result<u8, Error> {
    let count = number(value)?;
    if count as usize > LiteBlock::COUNT { Err(value.error(Fault::OutOfRange)) } else { Ok(count as u8) }
}

/// The text that comes right after these words. The search of `core` for a text in another one takes more than a kilobyte.
fn rest<'a>(text: &'a str, words: &str) -> Option<&'a str> {
    let start = text.as_bytes().windows(words.len()).position(|window| window == words.as_bytes())?;
    text.get(start + words.len()..)
}

/// The number in hexadecimal that comes right after these words.
fn after(text: &str, words: &str) -> Option<u16> {
    let rest = rest(text, words)?;
    let end = rest.bytes().position(|digit| !digit.is_ascii_hexdigit()).unwrap_or(rest.len());
    u16::from_str_radix(rest.get(..end)?, 16).ok()
}

fn data(text: &str) -> Option<[u8; 16]> {
    let mut data = [0; 16];
    let mut words = rest(text, "Data: ")?.split_ascii_whitespace();
    for byte in &mut data {
        *byte = oxiflipper_files::hex_byte(words.next()?).ok()?;
    }
    Some(data)
}

impl Load for Loading<'_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        (self.version, self.idm, self.pmm) = (None, None, None);
        (self.has_blocks, self.has_read, self.systems, self.now) = (false, false, None, None);
        self.card.clear(Identity::default(), Kind::Other);
        // The number that counts has a line of its own.
        if head.uid.len() == 8 { Ok(()) } else { Err(Fault::OutOfRange) }
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        let (key, value) = (field.key, field.value);
        if !self.is_identified() {
            match key {
                VERSION if self.version.is_none() => self.version = Some(number(value)?),
                IDM if self.idm.is_none() => self.idm = Some(eight_bytes(value)?),
                PMM if self.pmm.is_none() => self.pmm = Some(eight_bytes(value)?),
                _ => return Ok(false),
            }
            self.identify();
            return Ok(true);
        }
        match self.card.kind() {
            _ if matches!(key, VERSION | IDM | PMM | IC | TREE) => Ok(true),
            Kind::Lite => self.read_lite(key, value),
            Kind::Standard => self.read_standard(key, value),
            Kind::Other => Ok(false),
        }
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.close();
        for (is_there, key) in [(self.version.is_some(), VERSION), (self.idm.is_some(), IDM), (self.pmm.is_some(), PMM)]
        {
            if !is_there {
                return Err(Fault::Missing(key));
            }
        }
        // Systems that have no lines have their place, and nothing in them.
        Ok(())
    }
}
