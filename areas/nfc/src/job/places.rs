// SPDX-License-Identifier: GPL-3.0-only

//! The places in a card for a program that has no screen to go through: each has a number, and a line in fixed words. They
//! are the same places as those of the screens, in the same order.

use core::fmt::{self, Write as _};

use oxiflipper_desfire::{Application, Cipher, Contents, File, FileKind, Memory, Sharing, Who};
use oxiflipper_design::Text;
use oxiflipper_felica::{Kind as FelicaKind, Node, Purse, Service, Sort, System};

use crate::{
    held::Dump,
    part::{Cards, Family, takes},
    said::{self, file_bytes, find_file},
    work::{Data, Found, Level, Window},
};

/// "0.2.14", as numbers.
struct Way {
    steps: [u16; Self::MOST],
    count: usize,
}

impl Way {
    const MOST: usize = 3;

    fn of(part: &str) -> Option<Self> {
        let mut way = Self { steps: [0; Self::MOST], count: 0 };
        if part.is_empty() {
            return Some(way);
        }
        for step in part.split('.') {
            *way.steps.get_mut(way.count)? = step.parse().ok()?;
            way.count += 1;
        }
        Some(way)
    }

    fn steps(&self) -> &[u16] {
        &self.steps[..self.count]
    }
}

/// The lines from one on, as many as fit.
struct Rows {
    lines: Text<320>,
    from: u32,
    next: u32,
    total: u32,
}

impl Rows {
    fn add(&mut self, line: fmt::Arguments<'_>) {
        let at = self.total;
        self.total += 1;
        if at < self.from || self.next != 0 {
            return;
        }
        let line = Text::<112>::from_format(line);
        let is_first = self.lines.as_str().is_empty();
        if self.lines.as_str().len() + usize::from(!is_first) + line.as_str().len() > 320 {
            self.next = at;
            return;
        }
        let _ = write!(self.lines, "{}{}", if is_first { "" } else { "\n" }, line.as_str());
    }
}

/// What is at this place. None is when the card has no such place.
pub(super) fn look<C: Cards>(dump: &mut Dump, part: &str, from: u32) -> Option<Found> {
    let way = Way::of(part)?;
    let mut rows = Rows { lines: Text::default(), from, next: 0, total: 0 };
    let level = match dump {
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let card = Memory::kept(memory, *used);
            match way.steps() {
                [] => {
                    for (at, application) in card.applications().enumerate() {
                        rows.add(format_args!("{at} {}", OfApplication(&application)));
                    }
                    Level::Top
                }
                [at] => {
                    let application = card.applications().nth((*at).into())?;
                    if application.files().next().is_none() {
                        rows.add(format_args!("{at} {}", OfApplication(&application)));
                    }
                    for (place, file) in application.files().enumerate() {
                        rows.add(format_args!("{at}.{place} {}", OfFile(&file)));
                    }
                    Level::Application(u8::try_from(*at).ok()?)
                }
                [at, place, rest @ ..] => {
                    let (at, place) = (u8::try_from(*at).ok()?, u8::try_from(*place).ok()?);
                    let file = find_file(&card, at, place)?;
                    let has_records = file.records().nth(1).is_some();
                    match rest {
                        [] if has_records => {
                            for (number, record) in file.records().enumerate() {
                                rows.add(format_args!("{at}.{place}.{number} record {} bytes", record.len()));
                            }
                            Level::Records(at, place)
                        }
                        [] if file_bytes(&file).is_some() => {
                            return Some(within::<C>(dump, Data::File(at, place), from));
                        }
                        [] => {
                            rows.add(format_args!("{at}.{place} {}", OfFile(&file)));
                            Level::Application(at)
                        }
                        [number, ..] => {
                            file.records().nth((*number).into())?;
                            return Some(within::<C>(dump, Data::Record(at, place, *number), from));
                        }
                    }
                }
            }
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } && card.kind() != FelicaKind::Lite => {
            match way.steps() {
                [] => {
                    for (at, system) in card.systems().enumerate() {
                        let count = system.services().count();
                        rows.add(format_args!("{at} system {:04X} services={count}", system.code));
                    }
                    Level::Top
                }
                [at] => {
                    let system = card.systems().nth((*at).into())?;
                    for (place, node) in system.nodes().enumerate() {
                        rows.add(format_args!("{at}.{place} {}", OfNode(&system, &node)));
                    }
                    Level::System(u8::try_from(*at).ok()?)
                }
                [at, place] => {
                    let system = card.systems().nth((*at).into())?;
                    let node = system.nodes().nth((*place).into())?;
                    let (at, place) = (u8::try_from(*at).ok()?, u8::try_from(*place).ok()?);
                    if matches!(&node, Node::Service(service) if size(&system, service) > 0) {
                        return Some(within::<C>(dump, Data::Service(at, place), from));
                    }
                    rows.add(format_args!("{at}.{place} {}", OfNode(&system, &node)));
                    Level::System(at)
                }
                _ => return None,
            }
        }
        _ if way.count == 0 => return Some(within::<C>(dump, Data::Whole, from)),
        _ => return None,
    };
    Some(Found::Parts { level, lines: rows.lines, next: rows.next, total: rows.total })
}

fn within<C: Cards>(dump: &mut Dump, data: Data, from: u32) -> Found {
    Found::Within(data, said::bytes::<C>(dump, data, Window::start(from)))
}

/// How many bytes of a service were read.
fn size(system: &System<'_>, service: &Service) -> usize {
    system.blocks().filter(|block| block.service == service.code).count() * 16
}

struct OfApplication<'a, 'm>(&'a Application<'m>);

impl fmt::Display for OfApplication<'_, '_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0.id;
        write!(out, "app {a:02X}{b:02X}{c:02X}")?;
        if self.0.is_locked() {
            return out.write_str(" needs_key");
        }
        write!(out, " files={}", self.0.files().count())?;
        let Some(settings) = self.0.keys().settings() else { return Ok(()) };
        let cipher = match settings.cipher() {
            Some(Cipher::Des) => "des",
            Some(Cipher::TripleDes) => "3des",
            Some(Cipher::Aes) => "aes",
            None => "unknown",
        };
        write!(out, " key_type={cipher} keys={}", settings.count())
    }
}

struct OfFile<'a, 'm>(&'a File<'m>);

impl fmt::Display for OfFile<'_, '_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(file) = self;
        write!(out, "file {} ", file.id())?;
        match file.kind() {
            FileKind::Standard { size } => write!(out, "data {size} bytes")?,
            FileKind::Backup { size } => write!(out, "backup {size} bytes")?,
            FileKind::Value(_) => match file.value() {
                Some(value) => write!(out, "value {value}")?,
                None => out.write_str("value")?,
            },
            FileKind::Linear(records) => write!(out, "list {} records of {} bytes", records.count, records.size)?,
            FileKind::Cyclic(records) => write!(out, "ring {} records of {} bytes", records.count, records.size)?,
            FileKind::TransactionMac { .. } => out.write_str("signature")?,
            FileKind::Unknown(_) => out.write_str("unknown")?,
        }
        match file.sharing() {
            Some(Sharing::Plain) | None => {}
            Some(Sharing::Signed) => out.write_str(" signed")?,
            Some(Sharing::Enciphered) => out.write_str(" ciphered")?,
        }
        // One that has more than these has them for a few cards of other makers.
        if let Some(rights) = file.rights().next() {
            let (both, change) = (Holder(rights.read_and_write), Holder(rights.change));
            write!(out, " read={} write={} both={both} change={change}", Holder(rights.read), Holder(rights.write))?;
        }
        match file.contents() {
            Contents::NeedsKey => out.write_str(" needs_key"),
            Contents::Missing(_) => out.write_str(" not_read"),
            Contents::Beginning(bytes) => write!(out, " only {} read", bytes.len()),
            Contents::All(_) => Ok(()),
        }
    }
}

struct Holder(Who);

impl fmt::Display for Holder {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Who::Key(number) => write!(out, "key{number}"),
            Who::Anyone => out.write_str("anyone"),
            Who::Nobody => out.write_str("nobody"),
        }
    }
}

struct OfNode<'a, 'm>(&'a System<'m>, &'a Node);

impl fmt::Display for OfNode<'_, '_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let service = match self.1 {
            Node::Area(area) => return write!(out, "area {:04X}", area.code),
            Node::Service(service) => service,
        };
        let kind = match service.sort() {
            Sort::Random { is_read_only: false } => "data",
            Sort::Random { is_read_only: true } => "data read_only",
            Sort::Cyclic { is_read_only: false } => "ring",
            Sort::Cyclic { is_read_only: true } => "ring read_only",
            Sort::Purse(Purse::Direct | Purse::Cashback | Purse::Decrement | Purse::ReadOnly) => "value",
        };
        write!(out, "service {:04X} {kind} ", service.code)?;
        match (service.is_public(), size(self.0, service)) {
            (false, 0) => out.write_str("needs_key"),
            (true, 0) => out.write_str("not_read"),
            (_, size) => write!(out, "{size} bytes"),
        }
    }
}
