// SPDX-License-Identifier: GPL-3.0-only

//! One piece: what the firmware does not have of it, linked so that it can go anywhere in memory and calls the firmware
//! where that is.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use object::elf::SHF_ALLOC;
use object::{Object, ObjectSection, ObjectSymbol, SectionFlags};
use oxiflipper_modules::ALIGN;
use oxiflipper_pack::{ELSEWHERE, Linked, NOWHERE, PIECE, Part, Pieces, Program, Workspace, built};
use rustc_demangle::demangle;

use crate::base::{Base, Function, regions};
use crate::whole::Whole;

/// How the names of what belongs to a piece end, after its own. `firmware/src/piece.rs` makes them.
pub const RECORD: &str = ".record";
const OWNS: &str = ".owns";

pub struct Piece {
    /// Of its file on the card.
    pub name: String,
    /// The source files that only it may have code of.
    pub owns: Vec<String>,
    /// Whoever in the firmware asks for it, which is the only way there.
    pub gates: BTreeSet<String>,
    /// Its own sections of the object.
    inside: BTreeSet<usize>,
}

/// What all of them are made from.
#[derive(Clone, Copy)]
pub struct From<'f> {
    pub workspace: &'f Workspace,
    pub whole: &'f Whole,
    pub base: &'f Base,
    pub beside: &'f Pieces,
}

/// A piece as the linker made it.
pub struct Made {
    pub part: Part,
    /// All but the header of its file.
    pub body: Vec<u8>,
    /// How many functions of the firmware it calls.
    pub calls: usize,
}

impl Piece {
    /// Every one that the firmware asks for, and the names of the others, which nobody makes a file of.
    pub fn all(whole: &Whole, base: &Base) -> Result<(Vec<Self>, Vec<String>), Box<dyn Error>> {
        let names: BTreeSet<_> = whole.names(PIECE).map(|name| format!("{name}{PIECE}")).collect();
        let (mut pieces, mut others) = (Vec::new(), Vec::new());
        for name in names {
            let record = whole.with(&format!("{name}{RECORD}")).filter(|record| base.places.contains_key(record));
            let Some(record) = record else {
                others.push(name);
                continue;
            };
            let head = whole.with(&name).ok_or("a piece has no head")?;
            if base.places.contains_key(&head) {
                return Err(format!("the firmware leads to the head of {name}, so it has all of it").into());
            }
            // One that owns nothing has an empty list, which takes no place in the object.
            let owns = whole.bytes_of(&format!("{name}{OWNS}")).unwrap_or_default();
            let owns = str::from_utf8(owns)?.lines().map(str::to_owned).collect();
            let gates = whole.callers(record, &base.places).map(|section| section.label.clone()).collect();
            let (mut inside, mut next) = (BTreeSet::new(), vec![head]);
            while let Some(index) = next.pop() {
                let section = whole.sections.get(&index).filter(|_| !base.places.contains_key(&index));
                if let Some(section) = section.filter(|_| inside.insert(index)) {
                    next.extend(&section.leads_to);
                }
            }
            pieces.push(Self { name, owns, gates, inside });
        }
        // What it does with that is worse than never to find it: a role of the cable that only a piece knows leads into it.
        for other in &others {
            let record = whole.with(&format!("{other}{RECORD}"));
            if let Some(piece) = pieces.iter().find(|piece| record.is_some_and(|record| piece.inside.contains(&record)))
            {
                return Err(
                    format!("only {} asks for {other}, and a piece never brings another one", piece.name).into()
                );
            }
        }
        Ok((pieces, others))
    }

    /// What of this and of the other one is in both files, in bytes.
    pub fn shares(&self, other: &Self, whole: &Whole) -> u64 {
        self.inside.intersection(&other.inside).filter_map(|index| whole.sections.get(index)).map(|one| one.size).sum()
    }

    /// Links it. Whatever is wrong with it goes to `wrong`.
    pub fn make(
        &self,
        from: &From<'_>,
        others: &[Self],
        folder: &Path,
        wrong: &mut Vec<String>,
    ) -> Result<Made, Box<dyn Error>> {
        let From { workspace, whole, base, beside } = *from;
        let read = |at: u32, more: &[&str]| -> Result<_, Box<dyn Error>> {
            let into = folder.join(format!("at-{at:x}")).join(&self.name);
            beside.link(workspace, &self.name, at, &into, more)?;
            Ok((fs::read(&into)?, into))
        };
        let (program, path) = read(0, &NOWHERE)?;
        let before = wrong.len();
        self.look_at_memory(&program, wrong)?;
        self.look_at_files(&program, workspace, others, wrong)?;
        if wrong.len() > before {
            return Err(format!("{} is not made", self.name).into());
        }
        let (other, _) = read(ELSEWHERE, &["--strip-debug"])?;
        let linked = Linked {
            name: self.name.clone(),
            path,
            library: None,
            program: Program::read(&program, &[0])?,
            other: Program::read(&other, &[ELSEWHERE])?,
        };
        let (mut part, body) = linked.part(&BTreeSet::new())?;
        part.name.clone_from(&self.name);
        // The head begins with both.
        let words: Vec<_> = body.as_chunks().0.iter().take(2).map(|word| u32::from_le_bytes(*word)).collect();
        let [work, align] = words[..] else { return Err("there is nothing in it".into()) };
        if align as usize > ALIGN {
            return Err(format!("its errand has to be at a multiple of {align}").into());
        }
        part.work = work;
        let sections = self.inside.iter().filter_map(|index| whole.sections.get(index));
        let called: BTreeSet<_> = sections.flat_map(|section| &section.leads_to).collect();
        let is_function = |index: &&&usize| whole.sections.get(index).is_some_and(|section| section.is_code);
        let calls = called.iter().filter(|index| base.places.contains_key(index)).filter(is_function).count();
        Ok(Made { part, body, calls })
    }

    /// A piece has code and constants, and nothing else.
    fn look_at_memory(&self, program: &[u8], wrong: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
        let file = object::File::parse(program)?;
        for section in file.sections() {
            let is_there =
                matches!(section.flags(), SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(SHF_ALLOC));
            let name = section.name()?;
            if !is_there || section.size() == 0 || [".head", ".text", ".rodata"].contains(&name) {
                continue;
            }
            let here = file.symbols().filter(|symbol| symbol.section_index() == Some(section.index()));
            let names: Vec<_> =
                here.filter(|symbol| symbol.size() > 0).filter_map(|symbol| symbol.name().ok()).collect();
            let names: Vec<_> = names.iter().map(|name| format!("{:#}", demangle(name))).collect();
            let name = &self.name;
            wrong.push(format!(
                "{name} writes to {}, which is a `static`. It would be gone with the piece. What has to stay is of \
                 whoever asks for the piece, and goes with the job.",
                if names.is_empty() { "something without a name".to_owned() } else { names.join(" and ") }
            ));
        }
        Ok(())
    }

    /// It has something of each file that it owns, and nothing of one that another piece owns.
    fn look_at_files(
        &self,
        program: &[u8],
        workspace: &Workspace,
        others: &[Self],
        wrong: &mut Vec<String>,
    ) -> Result<(), Box<dyn Error>> {
        let of = |file: &str| others.iter().find(|other| other.owns.iter().any(|own| own == file));
        let lines = built::lines(program, &workspace.root, |file| of(file).is_some())?;
        let end = end_of(program)?;
        let (mut there, mut of_others) = (BTreeSet::new(), BTreeMap::new());
        for (at, file) in lines.into_iter().filter(|(at, _)| *at < end) {
            if let Some(other) = of(&file).filter(|other| other.name != self.name) {
                let function = function_at(program, at)?;
                let name =
                    function.as_ref().map_or_else(|| format!("{at:#x}"), |one| format!("{:#}", demangle(&one.name)));
                if !function.is_some_and(|one| one.is_anyones()) && !is_made_for(&name, &file, &workspace.root) {
                    of_others.insert(file, (&other.name, name));
                }
            } else {
                there.insert(file);
            }
        }
        for file in self.owns.iter().filter(|file| !there.contains(*file)) {
            wrong.push(format!("{} says that it owns {file}, and has nothing of it.", self.name));
        }
        for (file, (other, function)) in of_others {
            wrong.push(format!(
                "{} has code of {file}, which {other} owns, in {function}. A piece never runs another one: whoever asks \
                 for both asks for one after the other, or what both need is in a file that none of them owns.",
                self.name
            ));
        }
        Ok(())
    }
}

/// One of another file that was made for something in this one, such as what drops it. Who has that here has the same for
/// something else, and the compiler keeps one of the two. What it was made for would be here itself.
fn is_made_for(function: &str, file: &str, root: &Path) -> bool {
    let (written, made_for) = function.split_once("::<").unwrap_or((function, ""));
    module(root, file).is_some_and(|module| made_for.contains(&module) && !written.contains(&module))
}

/// Where the firmware has code of a piece, by the function that it is in, with who called that.
pub fn past_the_gate(pieces: &[Piece], from: &From<'_>) -> Result<Vec<String>, Box<dyn Error>> {
    let From { workspace, whole, base, .. } = *from;
    let of = |file: &str| pieces.iter().find(|piece| piece.owns.iter().any(|own| own == file));
    let mut found: BTreeMap<(String, String), u32> = BTreeMap::new();
    for (at, file) in built::lines(&base.bytes, &workspace.root, |file| of(file).is_some())? {
        if let Some((start, function)) = base.function(at as u32).filter(|(_, function)| !function.is_anyones()) {
            // The line is that of whoever had these steps first, so only the name says whose function it is.
            let is_of = |module: String| format!("{:#}", demangle(&function.name)).contains(&module);
            if function.is_also_steps && !module(&workspace.root, &file).is_some_and(is_of) {
                continue;
            }
            let first = found.entry((file, function.name.clone())).or_insert(u32::MAX);
            // What is at its start says where the function itself was written.
            *first = (*first).min(at as u32 - start);
        }
    }
    let calls = found.into_iter().filter_map(|((file, function), first)| {
        let piece = of(&file)?;
        let name = format!("{:#}", demangle(&function));
        if is_made_for(&name, &file, &workspace.root) {
            return None;
        }
        let who: BTreeSet<_> = match whole.with(&function) {
            Some(section) if first == 0 => whole.callers(section, &base.places).map(|one| one.label.clone()).collect(),
            _ => BTreeSet::new(),
        };
        let who = if who.is_empty() {
            format!("something of it is written into {name}")
        } else {
            format!("{name}, called by {}", who.into_iter().collect::<Vec<_>>().join(" and "))
        };
        Some(format!("The firmware has code of {file}, which {} owns: {who}.", piece.name))
    });
    Ok(calls.collect())
}

/// What the names of all that is in this file have, such as `oxiflipper_theme::old::`. What is no library is in programs of
/// many names, so there it begins behind that.
fn module(root: &Path, file: &str) -> Option<String> {
    let (package, path) = file.split_once("/src/")?;
    let folder = root.join(package);
    let path = path.strip_suffix(".rs")?.replace('/', "::");
    if !folder.join("src/lib.rs").exists() {
        return Some(format!("::{path}::"));
    }
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).ok()?;
    let name = manifest.lines().find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))?;
    Some(format!("{}::{path}::", name.replace('-', "_")))
}

fn end_of(program: &[u8]) -> Result<u64, Box<dyn Error>> {
    let ends = regions(program)?.into_iter().map(|region| u64::from(region.at) + region.bytes.len() as u64);
    Ok(ends.max().unwrap_or(0))
}

fn function_at(program: &[u8], at: u64) -> Result<Option<Function>, Box<dyn Error>> {
    let file = object::File::parse(program)?;
    let has_it = |symbol: &object::Symbol<'_, '_>| {
        let start = symbol.address() & !1;
        symbol.kind() == object::SymbolKind::Text && (start..start + symbol.size()).contains(&at)
    };
    file.symbols().find(has_it).map(|symbol| Function::new(&file, &symbol)).transpose()
}

/// What is in more than one of them, which the card has twice. By the pair.
pub fn twice<'p>(pieces: &'p [Piece], whole: &Whole) -> Vec<(&'p str, &'p str, u64)> {
    let pairs = pieces.iter().enumerate().flat_map(|(at, one)| pieces[at + 1..].iter().map(move |other| (one, other)));
    pairs
        .map(|(one, other)| (&*one.name, &*other.name, one.shares(other, whole)))
        .filter(|(.., both)| *both > 0)
        .collect()
}

/// The bytes of a record after the name, as `Listed` and `Record` have them.
pub fn record(part: &Part) -> Result<Vec<u8>, Box<dyn Error>> {
    let numbers = [u32::try_from(part.image)?, part.cold, 0, u32::try_from(part.moves)?, part.work];
    Ok(part.hash.into_iter().chain(numbers.into_iter().flat_map(u32::to_le_bytes)).collect())
}
