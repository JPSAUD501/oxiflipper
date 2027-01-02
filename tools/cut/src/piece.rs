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
use oxiflipper_pack::built::{self, Line};
use oxiflipper_pack::{ELSEWHERE, Linked, PIECE, Part, Pieces, Program, Workspace};
use rustc_demangle::demangle;

use crate::base::Base;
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
    pub linker: &'f Path,
    pub whole: &'f Whole,
    pub base: &'f Base,
    pub beside: &'f Pieces,
    /// Of the files that a piece owns, unless nobody knows them.
    pub lines: Option<&'f [Line]>,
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
            let inside = whole.led_to([head], |index| !base.places.contains_key(&index));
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

    /// Links it, or says what is wrong with it.
    pub fn make(
        &self,
        from: &From<'_>,
        others: &[Self],
        folder: &Path,
    ) -> Result<Result<Made, Vec<String>>, Box<dyn Error>> {
        let From { linker, whole, base, beside, .. } = *from;
        let read = |at: u32| -> Result<_, Box<dyn Error>> {
            let into = folder.join(format!("at-{at:x}")).join(&self.name);
            beside.link(linker.to_owned(), &self.name, at, &into, &["--strip-debug"])?;
            Ok((fs::read(&into)?, into))
        };
        let (program, path) = read(0)?;
        let wrong = [self.look_at_memory(&program)?, self.look_at_files(from, others)].concat();
        if !wrong.is_empty() {
            return Ok(Err(wrong));
        }
        let (other, _) = read(ELSEWHERE)?;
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
        Ok(Ok(Made { part, body, calls }))
    }

    /// A piece has code and constants, and nothing else.
    fn look_at_memory(&self, program: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
        let file = object::File::parse(program)?;
        let mut wrong = Vec::new();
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
        Ok(wrong)
    }

    /// It has something of each file that it owns, and nothing of one that another piece owns.
    fn look_at_files(&self, from: &From<'_>, others: &[Self]) -> Vec<String> {
        let From { workspace, whole, lines, .. } = *from;
        let Some(lines) = lines else { return Vec::new() };
        let (mut there, mut of_others) = (BTreeSet::new(), BTreeMap::new());
        for Line { section, file, .. } in lines.iter().filter(|line| self.inside.contains(&line.section)) {
            let Some(section) = whole.sections.get(section) else { continue };
            match owner(others, file).filter(|other| other.name != self.name) {
                Some(other) => {
                    if !section.is_anyones && !is_made_for(&section.label, file, &workspace.root) {
                        of_others.insert(file, (&other.name, &section.label));
                    }
                }
                None => _ = there.insert(file),
            }
        }
        let missing = self.owns.iter().filter(|file| !there.contains(file));
        let missing = missing.map(|file| format!("{} says that it owns {file}, and has nothing of it.", self.name));
        let of_others = of_others.into_iter().map(|(file, (other, function))| {
            format!(
                "{} has code of {file}, which {other} owns, in {function}. A piece never runs another one: whoever asks \
                 for both asks for one after the other, or what both need is in a file that none of them owns.",
                self.name
            )
        });
        missing.chain(of_others).collect()
    }
}

/// The piece that says this source file is its own.
fn owner<'p>(pieces: &'p [Piece], file: &str) -> Option<&'p Piece> {
    pieces.iter().find(|piece| piece.owns.iter().any(|own| own == file))
}

/// Where the code of the files is that a piece owns.
pub fn lines(pieces: &[Piece], whole: &Whole, workspace: &Workspace) -> Result<Vec<Line>, Box<dyn Error>> {
    built::lines(whole.bytes(), &workspace.root, |file| owner(pieces, file).is_some())
}

/// One of another file that was made for something in this one, such as what drops it. Who has that here has the same for
/// something else, and the compiler keeps one of the two. What it was made for would be here itself.
fn is_made_for(function: &str, file: &str, root: &Path) -> bool {
    let (written, made_for) = function.split_once("::<").unwrap_or((function, ""));
    module(root, file).is_some_and(|module| made_for.contains(&module) && !written.contains(&module))
}

/// Where the firmware has code of a piece, by the function that it is in, with who called that.
pub fn past_the_gate(pieces: &[Piece], from: &From<'_>) -> Vec<String> {
    let From { workspace, whole, base, lines, .. } = *from;
    let mut found = BTreeMap::new();
    for Line { section, at, file } in lines.into_iter().flatten().filter(|line| base.inside.contains(&line.section)) {
        if let Some(function) = whole.sections.get(section).filter(|function| !function.is_anyones) {
            // What is at its start says where the function itself was written.
            let (_, first) = found.entry((file, &function.label)).or_insert((*section, u64::MAX));
            *first = (*first).min(*at);
        }
    }
    let calls = found.into_iter().filter_map(|((file, name), (section, first))| {
        if is_made_for(name, file, &workspace.root) {
            return None;
        }
        let who: BTreeSet<_> = match first {
            0 => whole.callers(section, &base.places).map(|one| one.label.clone()).collect(),
            _ => BTreeSet::new(),
        };
        let who = if who.is_empty() {
            format!("something of it is written into {name}")
        } else {
            format!("{name}, called by {}", who.into_iter().collect::<Vec<_>>().join(" and "))
        };
        Some(format!("The firmware has code of {file}, which {} owns: {who}.", owner(pieces, file)?.name))
    });
    calls.collect()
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
