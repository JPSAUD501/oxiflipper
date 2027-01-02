// SPDX-License-Identifier: GPL-3.0-only

//! Which part of which area something opens. It is known without the code of any of them, so the device never loads one to
//! hear that it is not for it.

use oxiflipper_packed::{Pack, Rows};
use oxiflipper_ports::mods::is_for;
use oxiflipper_protocol::{
    Knows, Operations,
    oxi::{Operation, ProblemCode, Request, TagReadTechnology},
};

use crate::{
    area::{Card, Errand, Kinds},
    guests::Guest,
    memory::PartId,
    words::Both,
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

/// What an area says of itself, before it is packed.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Unpacked {
    pub card: &'static Card,
    /// Each with the number of its part.
    pub leads: &'static [(Lead, u8)],
    /// As [`Area::RESIDENT`](crate::Area::RESIDENT).
    pub stays: Option<u8>,
}

/// What is always there of an area, whether its code is or not: its [`Card`] and its [`Lead`]s, packed into one text. The
/// words of an [`Entry`](crate::Entry) are not in it, because nothing shows them.
#[derive(Clone, Copy)]
pub struct PackedCard {
    /// What [`Head`] has, and then a row for each way in.
    rows: Rows,
    guests: &'static [&'static dyn Guest],
}

/// What comes before the ways in.
struct Head {
    title: Both,
    is_in_menu: bool,
    stays: Option<u8>,
    ways: Ways,
}

/// A way into an area: a [`Lead`], or what its card has that no lead names.
#[derive(Clone, Copy)]
enum Way {
    Entry(&'static str),
    File(&'static str),
    /// By the number of the operation. It goes to the part of its file, or else to the first one.
    Does(u32),
    Operation(u32),
    FromFile(u32),
    Errand(u32),
    Tag(u32),
    Kind(&'static str),
}

/// How many kinds of [`Way`] there are. The number of a row is its kind and its part in one.
const WAYS: u32 = 8;

/// The ways into an area, each with the number of its part. Those that a lead names come first.
#[derive(Clone, Copy)]
struct Ways(Rows);

impl Iterator for Ways {
    type Item = (Way, u8);

    #[inline(never)]
    fn next(&mut self) -> Option<Self::Item> {
        let rows = &mut self.0;
        if rows.is_over() {
            return None;
        }
        let number = rows.count();
        let way = match number % WAYS {
            0 => Way::Entry(rows.text()),
            1 => Way::File(rows.text()),
            2 => Way::Does(rows.count()),
            3 => Way::Operation(rows.count()),
            4 => Way::FromFile(rows.count()),
            5 => Way::Errand(rows.count()),
            6 => Way::Tag(rows.count()),
            _ => Way::Kind(rows.text()),
        };
        Some((way, (number / WAYS) as u8))
    }
}

const fn write_way<const ROOM: usize>(way: Way, part: u8, to: &mut Pack<ROOM>) {
    let (kind, number, text) = match way {
        Way::Entry(name) => (0, None, name),
        Way::File(files) => (1, None, files),
        Way::Does(number) => (2, Some(number), ""),
        Way::Operation(number) => (3, Some(number), ""),
        Way::FromFile(number) => (4, Some(number), ""),
        Way::Errand(number) => (5, Some(number), ""),
        Way::Tag(number) => (6, Some(number), ""),
        Way::Kind(name) => (7, None, name),
    };
    to.count(part as u32 * WAYS + kind);
    match number {
        Some(number) => to.count(number),
        None => to.text(text),
    }
}

const fn is_same(one: &str, other: &str) -> bool {
    one.as_bytes().eq_ignore_ascii_case(other.as_bytes())
}

/// Whether one of these leads has the same name as this way in.
const fn is_led(leads: &[(Lead, u8)], way: Way) -> bool {
    let mut at = 0;
    while at < leads.len() {
        let is_it = match (leads[at].0, way) {
            (Lead::Entry(one), Way::Entry(other)) | (Lead::File(one), Way::File(other)) => is_same(one, other),
            (Lead::Operation(one), Way::Does(other)) => one as u32 == other,
            _ => false,
        };
        if is_it {
            return true;
        }
        at += 1;
    }
    false
}

/// For the registry, which packs each area with it.
#[doc(hidden)]
pub const fn write_area<const ROOM: usize>(area: &Unpacked, to: &mut Pack<ROOM>) {
    let Unpacked { card, leads, stays } = *area;
    to.text(card.name);
    card.title.write(to);
    let stays = match stays {
        Some(part) => part as u32 + 1,
        None => 0,
    };
    to.count(stays * 2 + card.is_in_menu as u32);
    let mut at = 0;
    while at < leads.len() {
        let (lead, part) = leads[at];
        let way = match lead {
            Lead::Entry(name) => Way::Entry(name),
            Lead::File(files) => Way::File(files),
            Lead::Operation(operation) => Way::Operation(operation as u32),
            Lead::FromFile(operation) => Way::FromFile(operation as u32),
            Lead::Errand(kind) => Way::Errand(kind as u32),
            Lead::Tag(technology) => Way::Tag(technology as u32),
            Lead::Kind(name) => Way::Kind(name),
        };
        write_way(way, part, to);
        at += 1;
    }
    let (entries, files) = (card.entries.len(), card.files.len());
    at = 0;
    while at < entries + files + card.operations.len() {
        let way = if at < entries {
            Way::Entry(card.entries[at].name)
        } else if at < entries + files {
            Way::File(card.files[at - entries])
        } else {
            Way::Does(card.operations[at - entries - files] as u32)
        };
        if !is_led(leads, way) {
            write_way(way, 0, to);
        }
        at += 1;
    }
}

impl PackedCard {
    #[doc(hidden)]
    pub const fn new(rows: Rows, guests: &'static [&'static dyn Guest]) -> Self {
        Self { rows, guests }
    }

    #[inline(never)]
    fn head(&self) -> Head {
        let mut rows = self.rows;
        rows.text();
        let (title, rest) = (Both::read(&mut rows), rows.count());
        Head {
            title,
            is_in_menu: !rest.is_multiple_of(2),
            stays: (rest / 2).checked_sub(1).map(|part| part as u8),
            ways: Ways(rows),
        }
    }

    fn ways(&self) -> Ways {
        self.head().ways
    }

    /// See [`Card::name`]. One that is not begun has none.
    pub fn name(&self) -> &'static str {
        let mut rows = self.rows;
        rows.text()
    }

    pub fn title(&self) -> Both {
        self.head().title
    }

    pub fn is_in_menu(&self) -> bool {
        self.head().is_in_menu
    }

    /// See [`Area::RESIDENT`](crate::Area::RESIDENT).
    pub(crate) fn stays(&self) -> Option<u8> {
        self.head().stays
    }

    pub(crate) const fn guests(&self) -> &'static [&'static dyn Guest] {
        self.guests
    }

    /// The names of its entries, those of the first part last.
    pub fn entries(&self) -> impl Iterator<Item = &'static str> {
        self.ways().filter_map(|(way, _)| if let Way::Entry(name) = way { Some(name) } else { None })
    }

    /// See [`Card::files`].
    pub fn files(&self) -> impl Iterator<Item = &'static str> {
        self.ways().filter_map(|(way, _)| if let Way::File(files) = way { Some(files) } else { None })
    }

    /// Whether it has this entry. Each has its first screen, which has no name.
    pub fn has(&self, entry: &str) -> bool {
        entry.is_empty() || self.entries().any(|name| name == entry)
    }

    /// Whether it opens this file.
    pub fn opens(&self, path: &str) -> bool {
        self.of_file(path).is_some()
    }

    /// Whether it is asked for the files that no area opens.
    fn finds_who_opens(&self) -> bool {
        self.files().any(|files| files == Kinds::ANY)
    }

    fn part(&self, is_it: impl Fn(Way) -> bool) -> Option<u8> {
        self.ways().find(|(way, _)| is_it(*way)).map(|(_, part)| part)
    }

    fn does(&self, operation: Operation) -> bool {
        let is_it = |way| matches!(way, Way::Does(one) | Way::Operation(one) if one == operation as u32);
        self.part(is_it).is_some()
    }

    fn of_operation(&self, operation: Operation, request: &Request<'_>) -> u8 {
        let operation = operation as u32;
        let from_file = |way| matches!(way, Way::FromFile(one) if one == operation);
        let part = if is_from_file(request) { self.part(from_file) } else { None };
        let part = part.or_else(|| self.part(|way| matches!(way, Way::Operation(one) if one == operation)));
        part.or_else(|| self.of_file(about(request).0)).unwrap_or(0)
    }

    fn of_file(&self, path: &str) -> Option<u8> {
        self.part(|way| matches!(way, Way::File(files) if is_for(files, path)))
    }
}

/// All areas, in the order of the registry.
#[derive(Clone, Copy)]
pub(crate) struct Leads(pub &'static [PackedCard]);

/// Those where more than their target says which part does it.
impl Knows for Leads {
    const KNOWN: Operations =
        Operations::of(&[Operation::TagRead, Operation::TagUse, Operation::TagCopy, Operation::SubghzKeep]);
}

impl Leads {
    fn all(self) -> impl Iterator<Item = (u8, &'static PackedCard)> {
        (0..).zip(self.0).filter(|(_, one)| !one.name().is_empty())
    }

    pub fn screen(self, area: &str, entry: &str) -> Option<PartId> {
        let (number, one) = self.all().find(|(_, one)| one.name() == area)?;
        let part = one.part(|way| matches!(way, Way::Entry(name) if name == entry));
        Some(PartId { area: number, part: part.unwrap_or(0) })
    }

    /// `area` is empty for whichever opens it.
    pub fn file(self, area: &str, path: &str) -> Option<PartId> {
        let is_it = |one: &PackedCard| one.opens(path) && (area.is_empty() || one.name() == area);
        let finds = |one: &PackedCard| one.finds_who_opens() && (area.is_empty() || one.name() == area);
        let (number, one) =
            self.all().find(|(_, one)| is_it(one)).or_else(|| self.all().find(|(_, one)| finds(one)))?;
        Some(PartId { area: number, part: one.of_file(path).unwrap_or(0) })
    }

    pub fn errand(self, kind: ErrandKind) -> Option<PartId> {
        let does = |way| matches!(way, Way::Errand(one) if one == kind as u32);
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
            let reads = |way| matches!(way, Way::Tag(one) if one == read.technology as u32);
            let part = self.all().find_map(|(area, one)| Some(PartId { area, part: one.part(reads)? }));
            return part.ok_or(ProblemCode::Unsupported);
        }
        let (target, kind) = about(request);
        let names = |one: &PackedCard| {
            let is_it = |way| matches!(way, Way::Kind(name) if name.eq_ignore_ascii_case(kind));
            target.is_empty() && one.part(is_it).is_some()
        };
        let is_named = self.all().any(|(_, one)| names(one));
        let mut areas = self.all().filter(|(_, one)| one.does(operation)).peekable();
        areas.peek().ok_or(ProblemCode::Unsupported)?;
        // What is done with any file, such as to copy it, is not about who opens it.
        let is_for_any = operation.name().starts_with("file.");
        let takes = |one: &PackedCard| match target {
            "" => !is_named || names(one),
            path => is_for_any || one.opens(path) || one.files().next().is_none(),
        };
        let (area, one) = areas.find(|(_, one)| takes(one)).ok_or(ProblemCode::Invalid)?;
        Ok(PartId { area, part: one.of_operation(operation, request) })
    }

    /// The part of this area that does it, when it does.
    pub fn operation_in(self, area: u8, request: &Request<'_>) -> Option<PartId> {
        let (_, one) = self.all().find(|(number, _)| *number == area)?;
        let (operation, target) = (request.operation()?, request.target().ok()?);
        let request = &request.read_for::<Self>().ok()?;
        let does = one.does(operation) && (target.is_empty() || one.opens(target));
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

/// The operations of an area that can lead to this part, as the device finds it.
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

/// Whether two areas say that they do the same errand, read or have the same kind of tag or open the same files, so that
/// nobody could tell which of them is meant.
#[doc(hidden)]
pub const fn are_apart(areas: &[Unpacked]) -> bool {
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
pub const fn leads_somewhere(area: &Unpacked, parts: u8) -> bool {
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
