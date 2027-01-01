// SPDX-License-Identifier: GPL-3.0-only

//! Which part of which area something opens. It is known without the code of any of them, so the device never loads one to
//! hear that it is not for it.

use oxiflipper_ports::mods::is_for;
use oxiflipper_protocol::{
    Knows, Operations,
    oxi::{Operation, ProblemCode, Request, TagReadTechnology},
};

use crate::{
    area::{Card, Errand},
    memory::PartId,
};

/// What leads into an area. The entries, the files and the operations of its card lead to its first part, unless it says
/// another one. An errand and a kind of tag are only here.
#[derive(Clone, Copy, Debug)]
pub enum Lead {
    /// One of the [`Entry`](crate::Entry)s of its card: "copy".
    Entry(&'static str),
    /// Files, as its card has them: ".ir".
    File(&'static str),
    Operation(Operation),
    /// The same, for one that finds what it is about in a file, when another part waits for it on the air.
    FromFile(Operation),
    /// Of all areas, one does each kind.
    Errand(ErrandKind),
    /// What reads this kind of tag for `tag.read`. One area has each.
    Tag(TagReadTechnology),
    /// The name of a kind of card, tag or key, for an operation on one that is in no file. The part is still the one of
    /// the operation. The first area has the kinds that nobody names.
    Kind(&'static str),
}

/// An [`Errand`], without what it is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrandKind {
    Pick,
    PickMod,
    DeleteMod,
    Delete,
    Name,
    Place,
    Details,
}

impl Errand {
    pub const fn kind(&self) -> ErrandKind {
        match self {
            Self::Pick(_) => ErrandKind::Pick,
            Self::PickMod => ErrandKind::PickMod,
            Self::DeleteMod(_) => ErrandKind::DeleteMod,
            Self::Delete(_) => ErrandKind::Delete,
            Self::Name(_) => ErrandKind::Name,
            Self::Place(_) => ErrandKind::Place,
            Self::Details(_) => ErrandKind::Details,
        }
    }
}

/// What is always there of an area, whether its code is or not.
#[derive(Clone, Copy)]
pub struct Resident {
    pub card: &'static Card,
    /// Each with the number of its part.
    pub leads: &'static [(Lead, u8)],
    /// As [`Area::RESIDENT`](crate::Area::RESIDENT).
    pub stays: Option<u8>,
}

impl Resident {
    fn part(&self, is_it: impl Fn(&Lead) -> bool) -> Option<u8> {
        self.leads.iter().find(|(lead, _)| is_it(lead)).map(|(_, part)| *part)
    }

    /// One that is not begun has no name.
    const fn is_there(&self) -> bool {
        !self.card.name.is_empty()
    }
}

/// All areas, in the order of the registry.
#[derive(Clone, Copy)]
pub(crate) struct Leads(pub &'static [Resident]);

/// Those where more than their target says which part does it.
impl Knows for Leads {
    const KNOWN: Operations =
        Operations::of(&[Operation::TagRead, Operation::TagUse, Operation::TagCopy, Operation::SubghzKeep]);
}

impl Leads {
    fn all(self) -> impl Iterator<Item = (u8, &'static Resident)> {
        (0..).zip(self.0).filter(|(_, one)| one.is_there())
    }

    pub fn screen(self, area: &str, entry: &str) -> Option<PartId> {
        let (number, one) = self.all().find(|(_, one)| one.card.name == area)?;
        let part = one.part(|lead| matches!(lead, Lead::Entry(name) if *name == entry));
        Some(PartId { area: number, part: part.unwrap_or(0) })
    }

    /// `area` is empty for whichever opens it.
    pub fn file(self, area: &str, path: &str) -> Option<PartId> {
        let is_it = |one: &Resident| one.card.opens(path) && (area.is_empty() || one.card.name == area);
        let finds = |one: &Resident| one.card.finds_who_opens() && (area.is_empty() || one.card.name == area);
        let (number, one) =
            self.all().find(|(_, one)| is_it(one)).or_else(|| self.all().find(|(_, one)| finds(one)))?;
        Some(PartId { area: number, part: one.of_file(path).unwrap_or(0) })
    }

    pub fn errand(self, kind: ErrandKind) -> Option<PartId> {
        let does = |lead: &Lead| matches!(lead, Lead::Errand(one) if *one == kind);
        self.all().find_map(|(area, one)| Some(PartId { area, part: one.part(does)? }))
    }

    /// Two areas may do the same, each with its own files or its own kind of tag. One that opens no kind of its own does it
    /// with any.
    pub fn operation(self, request: &Request<'_>) -> Result<PartId, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        let request = &request.read_for::<Self>().map_err(|_| ProblemCode::Invalid)?;
        if let Request::TagRead(read) = request
            && read.technology != TagReadTechnology::Any
        {
            let reads = |lead: &Lead| matches!(lead, Lead::Tag(one) if *one == read.technology);
            let part = self.all().find_map(|(area, one)| Some(PartId { area, part: one.part(reads)? }));
            return part.ok_or(ProblemCode::Unsupported);
        }
        let (target, kind) = about(request);
        let names = |one: &Resident| {
            let is_it = |lead: &Lead| matches!(lead, Lead::Kind(name) if name.eq_ignore_ascii_case(kind));
            target.is_empty() && one.part(is_it).is_some()
        };
        let is_named = self.all().any(|(_, one)| names(one));
        let mut areas = self.all().filter(|(_, one)| one.card.operations.contains(&operation)).peekable();
        areas.peek().ok_or(ProblemCode::Unsupported)?;
        // What is done with any file, such as to copy it, is not about who opens it.
        let is_for_any = operation.name().starts_with("file.");
        let takes = |one: &Resident| match target {
            "" => !is_named || names(one),
            path => is_for_any || one.card.files.is_empty() || one.card.opens(path),
        };
        let (area, one) = areas.find(|(_, one)| takes(one)).ok_or(ProblemCode::Invalid)?;
        Ok(PartId { area, part: one.of_operation(operation, request) })
    }

    /// The part of this area that does it, when it does.
    pub fn operation_in(self, area: u8, request: &Request<'_>) -> Option<PartId> {
        let (_, one) = self.all().find(|(number, _)| *number == area)?;
        let (operation, target) = (request.operation()?, request.target().ok()?);
        let request = &request.read_for::<Self>().ok()?;
        let does = one.card.operations.contains(&operation) && (target.is_empty() || one.card.opens(target));
        does.then(|| PartId { area, part: one.of_operation(operation, request) })
    }
}

/// Whether what it is to keep was recorded before.
const fn is_from_file(request: &Request<'_>) -> bool {
    matches!(request, Request::SubghzKeep(one) if !one.from.is_empty())
}

/// The file that it is about, or the kind of card, tag or key when that is in no file.
fn about<'a>(request: &Request<'a>) -> (&'a str, &'a str) {
    match request {
        Request::TagUse(one) => (one.path, one.kind),
        Request::TagCopy(one) => (one.path, one.kind),
        request => (request.target().unwrap_or_default(), ""),
    }
}

/// The operations of an area that can lead to this part, as [`Resident::of_operation`] finds it.
pub(crate) const fn led_to(part: u8, card: &Card, leads: &[(Lead, u8)]) -> Operations {
    let mut led = Operations::NONE;
    let mut one = 0;
    while one < card.operations.len() {
        let operation = card.operations[one];
        let (mut is_named, mut opens_files, mut is_led) = (false, false, false);
        let mut at = 0;
        while at < leads.len() {
            let is_here = leads[at].1 == part;
            match leads[at].0 {
                Lead::Operation(other) if other as u16 == operation as u16 => {
                    is_named = true;
                    is_led |= is_here;
                }
                Lead::FromFile(other) if other as u16 == operation as u16 => is_led |= is_here,
                Lead::Tag(_) if matches!(operation, Operation::TagRead) => is_led |= is_here,
                Lead::File(_) => opens_files |= is_here,
                _ => {}
            }
            at += 1;
        }
        // What no lead names goes to the part of its file, or else to the first one.
        if is_led || !is_named && (opens_files || part == 0) {
            led = led.and(operation);
        }
        one += 1;
    }
    led
}

impl Resident {
    fn of_operation(&self, operation: Operation, request: &Request<'_>) -> u8 {
        let from_file = |lead: &Lead| matches!(lead, Lead::FromFile(one) if *one == operation);
        let part = if is_from_file(request) { self.part(from_file) } else { None };
        let part = part.or_else(|| self.part(|lead| matches!(lead, Lead::Operation(one) if *one == operation)));
        part.or_else(|| self.of_file(about(request).0)).unwrap_or(0)
    }

    fn of_file(&self, path: &str) -> Option<u8> {
        self.part(|lead| matches!(lead, Lead::File(files) if is_for(files, path)))
    }
}

/// Whether two areas say that they do the same errand, read or have the same kind of tag or open the same files, so that
/// nobody could tell which of them is meant.
#[doc(hidden)]
pub const fn are_apart(areas: &[Resident]) -> bool {
    let mut one = 0;
    while one < areas.len() {
        let mut other = one + 1;
        while other < areas.len() {
            if share_a_lead(areas[one].leads, areas[other].leads) || share_a_file(areas[one].card, areas[other].card) {
                return false;
            }
            other += 1;
        }
        one += 1;
    }
    true
}

const fn share_a_lead(some: &[(Lead, u8)], others: &[(Lead, u8)]) -> bool {
    let mut one = 0;
    while one < some.len() {
        let mut other = 0;
        while other < others.len() {
            let is_same = match (some[one].0, others[other].0) {
                (Lead::Errand(one), Lead::Errand(other)) => one as u8 == other as u8,
                (Lead::Tag(one), Lead::Tag(other)) => one as u8 == other as u8,
                (Lead::Kind(one), Lead::Kind(other)) => one.as_bytes().eq_ignore_ascii_case(other.as_bytes()),
                _ => false,
            };
            if is_same {
                return true;
            }
            other += 1;
        }
        one += 1;
    }
    false
}

const fn share_a_file(some: &Card, others: &Card) -> bool {
    let mut one = 0;
    while one < some.files.len() {
        let mut other = 0;
        while other < others.files.len() {
            if some.files[one].as_bytes().eq_ignore_ascii_case(others.files[other].as_bytes()) {
                return true;
            }
            other += 1;
        }
        one += 1;
    }
    false
}

/// Whether each lead of an area is to one of its parts, and its card has what it says.
#[doc(hidden)]
pub const fn leads_somewhere(area: &Resident, parts: u8) -> bool {
    let mut at = 0;
    while at < area.leads.len() {
        let (lead, part) = area.leads[at];
        let is_known = match lead {
            Lead::Entry(name) => {
                let mut is_there = false;
                let mut at = 0;
                while at < area.card.entries.len() {
                    is_there |= area.card.entries[at].name.as_bytes().eq_ignore_ascii_case(name.as_bytes());
                    at += 1;
                }
                is_there
            }
            Lead::File(end) => {
                let mut is_there = false;
                let mut at = 0;
                while at < area.card.files.len() {
                    is_there |= area.card.files[at].as_bytes().eq_ignore_ascii_case(end.as_bytes());
                    at += 1;
                }
                is_there
            }
            Lead::Operation(operation) | Lead::FromFile(operation) => {
                let mut is_there = false;
                let mut at = 0;
                while at < area.card.operations.len() {
                    is_there |= area.card.operations[at] as u32 == operation as u32;
                    at += 1;
                }
                is_there
            }
            Lead::Errand(_) | Lead::Tag(_) | Lead::Kind(_) => true,
        };
        if !is_known || part >= parts {
            return false;
        }
        at += 1;
    }
    true
}
