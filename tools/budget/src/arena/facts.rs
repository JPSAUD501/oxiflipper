// SPDX-License-Identifier: GPL-3.0-only

//! How large each block is, as the program itself says it: a future, a room, a piece of code. What has no name there is an
//! error, so nobody counts with a size of last week.

use std::alloc::Layout;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ops::Range;

use oxiflipper_modules::{ALIGN, Record};
use oxiflipper_pack::built::{self, Value};
use oxiflipper_pack::types::{Type, Types};
use oxiflipper_pack::{PIECE, packages::Package};
use oxiflipper_ui::mark_of;

use super::place::{Ask, End, MOST};
use crate::oversized::Linked;

/// How the record of a piece ends, behind the name of its file.
const RECORD: &str = ".record";

pub type Found<T> = Result<T, Box<dyn Error>>;

/// A kind of block whose type is in the name of whoever makes it, so every one of them is known.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Maker {
    /// `placed.rs`: a future.
    Placed,
    /// `kept.rs`.
    Kept,
    /// `placed.rs`: what an interrupt has too.
    Shared,
    /// `placed.rs`: what only a module on the header has.
    Boxed,
    /// `works.rs` of the whole firmware: what never goes back.
    Lasting,
}

impl Maker {
    const ALL: [Self; 5] = [Self::Placed, Self::Kept, Self::Shared, Self::Boxed, Self::Lasting];

    /// The function or the type, and its parameter.
    const fn path(self) -> (&'static str, &'static str) {
        match self {
            Self::Placed => ("whole::placed::Placed", "F"),
            Self::Kept => ("whole::kept::Kept", "T"),
            Self::Shared => ("whole::placed::Kept", "T"),
            Self::Boxed => ("whole::placed::Boxed", "T"),
            Self::Lasting => ("whole::works::lasting", "T"),
        }
    }

    const fn end(self) -> End {
        match self {
            Self::Placed | Self::Shared | Self::Boxed => End::High,
            Self::Kept | Self::Lasting => End::Low,
        }
    }
}

pub struct Facts {
    pub arena: Range<usize>,
    types: Types,
    /// By who makes it.
    made: BTreeMap<Maker, BTreeSet<Type>>,
    /// Those that somebody asked for.
    asked: RefCell<BTreeSet<(Maker, String)>>,
    /// What an area has, by the mark of its name.
    areas: BTreeMap<u16, Shapes>,
    /// By name, without what every name ends with: the code, and what its errand works in.
    pieces: BTreeMap<String, (usize, usize)>,
    asked_pieces: RefCell<BTreeSet<String>>,
    /// By the name of the file: the code, and what a work takes.
    pub parts: BTreeMap<String, (usize, usize)>,
    /// The id of each, and all that is in memory while it is open.
    pub apps: Vec<(String, usize)>,
}

/// As `oxiflipper_ui::Shapes`.
#[derive(Clone, Copy)]
pub struct Shapes {
    pub room: Shape,
    pub held: Shape,
    pub job: Shape,
}

#[derive(Clone, Copy)]
pub struct Shape {
    area: u16,
    first: Layout,
    each: Layout,
    count: usize,
}

impl Shape {
    /// As `plan` in `firmware/src/rooms.rs`.
    fn behind(&self, front: Layout) -> Found<Layout> {
        let row = Layout::from_size_align(self.each.size() * self.count, self.each.align())?;
        Ok(front.extend(self.first)?.0.extend(row)?.0)
    }
}

pub fn ask(what: impl Into<String>, layout: Layout, end: End, frees: bool) -> Ask {
    Ask { what: what.into(), layout, end, frees }
}

impl Facts {
    pub fn read(linked: &Linked, apps: &[Package]) -> Found<Self> {
        let program = built::Program::read(&linked.bytes, &linked.workspace.root)?;
        let arena = program.arena.as_ref().ok_or("the program does not say where its arena is")?;
        let arena = arena.start.try_into()?..arena.end.try_into()?;
        let types = Types::read(&linked.bytes)?;
        let shelf = format!("oxiflipper_modules::shelf::Shelf<{MOST}>");
        types
            .named(&shelf)
            .ok_or_else(|| format!("the arena is no {shelf} any more: arena/place.rs has to say what"))?;

        let made = Maker::ALL.map(|maker| {
            let (path, parameter) = maker.path();
            let made = types.given(path, parameter).into_iter().filter(|made| made.size > 0);
            (maker, made.collect())
        });
        let mut pieces = BTreeMap::new();
        for value in &program.values {
            let Some(name) = value.name.strip_suffix(RECORD).and_then(|name| name.strip_suffix(PIECE)) else {
                continue;
            };
            let bytes = built::Program::bytes_of(&linked.bytes, value)?;
            let filled = bytes.last_chunk().ok_or("the record of a piece is too short")?;
            pieces.insert(name.to_owned(), Record::sizes(filled));
        }
        let parts = linked.parts.as_ref().ok_or("the program has no parts")?.all.iter();
        let parts = parts.map(|part| (part.name.clone(), (part.image + part.zeros as usize, part.work as usize)));
        let mut apps: Vec<_> = apps.iter().map(|app| (app.id.clone(), app.memory as usize)).collect();
        apps.sort_by_key(|(_, memory)| *memory);
        let areas = areas(&types, &linked.bytes, &program.values)?;
        Ok(Self {
            arena,
            types,
            made: made.into(),
            asked: RefCell::default(),
            areas,
            pieces,
            asked_pieces: RefCell::default(),
            parts: parts.collect(),
            apps,
        })
    }

    pub fn layout_of(&self, name: &str) -> Found<Layout> {
        let of = self.types.named(name).ok_or_else(|| format!("the program has no type {name}"))?;
        layout(&of)
    }

    /// What all of these made whose type begins like that, the largest first. The names of closures in a function differ
    /// only in their end.
    pub fn all_made(&self, maker: Maker, name: &str) -> Found<Vec<Ask>> {
        let mut all: Vec<_> = self.made[&maker].iter().filter(|made| made.name.starts_with(name)).collect();
        all.sort_by_key(|made| std::cmp::Reverse(made.size));
        if all.is_empty() {
            return Err(format!("nobody puts {name} in the arena as {maker:?} any more").into());
        }
        self.asked.borrow_mut().extend(all.iter().map(|made| (maker, made.name.clone())));
        all.into_iter().map(|made| Ok(ask(short(&made.name), layout(made)?, maker.end(), false))).collect()
    }

    /// The largest of these.
    pub fn made(&self, maker: Maker, name: &str) -> Found<Ask> {
        Ok(self.all_made(maker, name)?.swap_remove(0))
    }

    /// Everything that is in the program and that nobody asked for, without what is known to be elsewhere.
    pub fn forgotten(
        &self,
        is_elsewhere: impl Fn(Maker, &str) -> bool,
        is_piece_elsewhere: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let (asked, asked_pieces) = (self.asked.borrow(), self.asked_pieces.borrow());
        let made = self.made.iter().flat_map(|(maker, all)| all.iter().map(|made| (*maker, made)));
        let made = made.filter(|(maker, made)| !asked.contains(&(*maker, made.name.clone())));
        let made = made.filter(|(maker, made)| !is_elsewhere(*maker, &made.name));
        let made = made.map(|(maker, made)| format!("{maker:?} `{}`, {} bytes", made.name, made.size));
        let pieces = self.pieces.iter().filter(|(name, _)| !asked_pieces.contains(*name) && !is_piece_elsewhere(name));
        made.chain(pieces.map(|(name, (code, work))| format!("{name}{PIECE}, {} bytes", code + work))).collect()
    }

    /// What is asked for with this type in `firmware/src`.
    pub fn raw(&self, name: &str, end: End, frees: bool) -> Found<Ask> {
        Ok(ask(short(name), self.layout_of(name)?, end, frees))
    }

    /// A piece with its errand: `read` in `firmware/src/piece.rs`.
    pub fn piece(&self, name: &str) -> Found<Ask> {
        let (code, work) = *self.pieces.get(name).ok_or_else(|| format!("the program has no {name}{PIECE}"))?;
        self.asked_pieces.borrow_mut().insert(name.to_owned());
        let (code, work) = (Layout::from_size_align(code, ALIGN)?, Layout::from_size_align(work, ALIGN)?);
        Ok(ask(format!("{name}{PIECE}"), code.extend(work)?.0, End::High, true))
    }

    /// What is in a block that only says so in its second field, as `Space` and `Samples` in `firmware/src/platform/sets.rs`.
    pub fn typed_block(&self, name: &str) -> Found<Ask> {
        let marker = self.types.field(name, "__1").ok_or_else(|| format!("{name} does not say what it has"))?.1;
        let inside = self.types.given(&marker.name, "T").pop_first();
        let inside = inside.ok_or_else(|| format!("{name} has nothing in it"))?;
        Ok(ask(short(name), layout(&inside)?, End::High, true))
    }

    /// The memory for a wait, whose size is in the name of its type: `firmware/src/wait_room.rs`.
    pub fn wait_room(&self, whose: &str, field: &str) -> Found<Ask> {
        let room = self.types.field(whose, field).ok_or_else(|| format!("{whose} has no {field}"))?.1;
        let size = room.name.rsplit_once('<').and_then(|(_, size)| size.strip_suffix('>')?.parse().ok());
        let size = size.ok_or_else(|| format!("{} does not say how large it is", room.name))?;
        Ok(ask(short(&room.name), Layout::from_size_align(size, ALIGN)?, End::High, true))
    }

    /// The same for one that is as large as the largest future that this function begins.
    pub fn largest_wait(&self, function: &str) -> Found<Ask> {
        let all = self.types.given(function, "F");
        let largest = all.iter().max_by_key(|wait| wait.size).ok_or_else(|| format!("{function} begins nothing"))?;
        let align = all.iter().map(|wait| wait.align).max().unwrap_or(1);
        Ok(ask(short(function), Layout::from_size_align(largest.size, align)?, End::High, true))
    }

    /// What an area keeps while it is open.
    pub fn room(&self, area: &str) -> Found<Ask> {
        let front = self.layout_of("oxiflipper_ui::seat::Front")?;
        Ok(ask(format!("room of {area}"), self.shapes(area)?.room.behind(front)?, End::High, true))
    }

    /// What its works keep, when that is anything.
    pub fn held(&self, area: &str) -> Found<Option<Ask>> {
        let held =
            ask(format!("held of {area}"), self.shapes(area)?.held.behind(Layout::new::<()>())?, End::High, true);
        Ok(Some(held).filter(|held| held.layout.size() > 0))
    }

    /// What a job was asked for, and what it found.
    pub fn slip(&self, area: &str) -> Found<Ask> {
        let inside = self.layout_of("whole::slips::Inside")?;
        Ok(ask(format!("slip of {area}"), self.shapes(area)?.job.behind(inside)?, End::High, true))
    }

    fn shapes(&self, area: &str) -> Found<&Shapes> {
        Ok(self.areas.get(&mark_of(area)).ok_or_else(|| format!("the program has no area {area}"))?)
    }

    /// The code of a part and what is behind it: `layout` in `firmware/src/loader.rs`.
    pub fn code(&self, file: &str) -> Found<Ask> {
        let code = Layout::from_size_align(self.part(file)?.0, ALIGN)?;
        Ok(ask(file, code.extend(self.layout_of("whole::loader::Kept")?)?.0, End::Low, true))
    }

    pub fn work(&self, file: &str) -> Found<Ask> {
        let work = Layout::from_size_align(self.part(file)?.1, ALIGN)?;
        Ok(ask(format!("work of {file}"), work, End::High, true))
    }

    pub fn part(&self, file: &str) -> Found<(usize, usize)> {
        Ok(*self.parts.get(file).ok_or_else(|| format!("there is no {file}"))?)
    }
}

fn layout(of: &Type) -> Found<Layout> {
    Ok(Layout::from_size_align(of.size, of.align)?)
}

/// Without what every name has, and what it was made for.
fn short(name: &str) -> String {
    let name = name.strip_prefix("whole::").unwrap_or(name);
    let name = name.split_once("::{async").map_or(name, |(name, _)| name);
    name.chars().take(60).collect()
}

/// The table that `areas!` makes, out of the constants of the program.
fn areas(types: &Types, program: &[u8], values: &[Value]) -> Found<BTreeMap<u16, Shapes>> {
    const SHAPES: &str = "oxiflipper_ui::cases::Shapes";
    const SHAPE: &str = "oxiflipper_ui::cases::Shape";
    const LABEL: &str = "oxiflipper_ui::cases::Label";
    let value = values.iter().find(|value| value.name.ends_with("::SHAPES")).ok_or("the program has no SHAPES")?;
    let bytes = built::Program::bytes_of(program, value)?;
    let at = |of: &str, field: &str| {
        let (at, _) = types.field(of, field).ok_or_else(|| format!("{of} has no {field}"))?;
        Ok::<_, Box<dyn Error>>(at)
    };
    let [room, held, job] = [at(SHAPES, "room")?, at(SHAPES, "held")?, at(SHAPES, "job")?];
    let [first, each, count] = [at(SHAPE, "first")?, at(SHAPE, "each")?, at(SHAPE, "count")?];
    let [area, align, size] = [at(LABEL, "area")?, at(LABEL, "align")?, at(LABEL, "size")?];
    let label = |bytes: &[u8]| {
        let whole = bytes.get(size..).and_then(|bytes| bytes.first_chunk()).ok_or("a label is cut")?;
        let mark = bytes.get(area..).and_then(|bytes| bytes.first_chunk()).ok_or("a label is cut")?;
        let layout = Layout::from_size_align(u32::from_le_bytes(*whole) as usize, bytes[align].into())?;
        Ok::<_, Box<dyn Error>>((u16::from_le_bytes(*mark), layout))
    };
    let shape = |bytes: &[u8]| {
        let ((area, first), (_, each)) = (label(&bytes[first..])?, label(&bytes[each..])?);
        Ok::<_, Box<dyn Error>>(Shape { area, first, each, count: bytes[count].into() })
    };
    let one = types.named(SHAPES).ok_or("the program has no Shapes")?.size;
    let all = bytes.chunks_exact(one).map(|bytes| {
        let shapes = Shapes { room: shape(&bytes[room..])?, held: shape(&bytes[held..])?, job: shape(&bytes[job..])? };
        Ok((shapes.room.area, shapes))
    });
    all.collect()
}
